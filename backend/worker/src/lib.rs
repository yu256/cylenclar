use base64::{engine::general_purpose, Engine as _};
use cylenclar_application::{
    action_states, auto_complete, calendar, contracts, events, notifications, pending_items,
    upcoming, ApplicationError, AutoCompleteReader, BatchActionStateInput, CalendarItemView, Clock,
    ContractInput, ContractOccurrenceDetailView, ContractOccurrenceReader,
    ContractOccurrenceWriter, ContractOverviewView, DispatchReport, EventInput, EventReader,
    EventWriter, NotificationJob, NotificationPreferencesInput, NotificationSettingsView,
    NotificationTargetReader, NotificationTargetWriter, PendingItemStatusFilter, PendingItemView,
    PushSender, PushSubscriptionInput, SessionView, SystemClock, UpcomingItemView,
};
use cylenclar_domain::{
    ContractId, ContractOccurrence, ContractOccurrenceId, EventActionState, EventId,
    OccurrenceActionState,
};
use cylenclar_infrastructure::RepositoryKind;
use js_sys::Uint8Array;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use web_push_native::{jwt_simple::algorithms::ES256KeyPair, Auth as WebPushAuth, WebPushBuilder};
use worker::{
    console_error, console_log, event, Context, Env, Error, Fetch, Headers, MessageBatch,
    MessageExt, Method, Request, RequestInit, Response, Result, ScheduleContext, ScheduledEvent,
};

pub mod auth;

#[derive(Debug, Serialize)]
struct ErrorResponse<'a> {
    error: &'a str,
}

#[derive(Debug, Serialize)]
struct OkResponse {
    ok: bool,
}

#[derive(Debug, Deserialize)]
struct RangeQuery {
    from: cylenclar_domain::LocalDateTime,
    to: cylenclar_domain::LocalDateTime,
}

#[derive(Debug, Deserialize)]
struct UpcomingQuery {
    days: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct PendingItemsQuery {
    #[serde(default = "default_pending_status")]
    status: PendingItemStatusFilter,
    #[serde(default)]
    all: bool,
    days_behind: Option<u32>,
    days_ahead: Option<u32>,
}

fn default_pending_status() -> PendingItemStatusFilter {
    PendingItemStatusFilter::Pending
}

fn default_days_behind() -> u32 {
    7
}

fn default_days_ahead() -> u32 {
    30
}

impl PendingItemsQuery {
    fn range(&self) -> (Option<u32>, Option<u32>) {
        if self.all {
            return (None, None);
        }

        (
            Some(self.days_behind.unwrap_or_else(default_days_behind)),
            Some(self.days_ahead.unwrap_or_else(default_days_ahead)),
        )
    }
}

#[derive(Debug, Deserialize)]
struct EventActionStateInput {
    action_state: EventActionState,
}

#[derive(Debug, Deserialize)]
struct OccurrenceActionStateInput {
    action_state: OccurrenceActionState,
}

struct WorkerPushSender {
    vapid_private_key_pem: Option<String>,
    vapid_subject: Option<String>,
}

impl WorkerPushSender {
    fn from_env(env: &Env) -> Self {
        let vapid_private_key_pem = env
            .secret("VAPID_PRIVATE_KEY_PEM")
            .ok()
            .map(|value| value.to_string());
        let vapid_subject = env
            .secret("VAPID_SUBJECT")
            .ok()
            .map(|value| value.to_string());
        if vapid_private_key_pem.is_none() {
            console_error!(
                "VAPID_PRIVATE_KEY_PEM is not configured — push notifications will fail"
            );
        }
        if vapid_subject.is_none() {
            console_error!("VAPID_SUBJECT is not configured — push notifications will fail");
        }
        Self {
            vapid_private_key_pem,
            vapid_subject,
        }
    }
}

#[async_trait::async_trait(?Send)]
impl PushSender for WorkerPushSender {
    async fn send(
        &self,
        subscription: &cylenclar_domain::PushSubscription,
        message: &cylenclar_application::NotificationMessage,
    ) -> std::result::Result<Option<u16>, String> {
        let Some(vapid_private_key_pem) = self.vapid_private_key_pem.as_deref() else {
            return Err("VAPID_PRIVATE_KEY_PEM is not configured".to_owned());
        };
        let Some(vapid_subject) = self.vapid_subject.as_deref() else {
            return Err("VAPID_SUBJECT is not configured".to_owned());
        };

        let endpoint = subscription
            .endpoint
            .parse()
            .map_err(|error| format!("invalid push endpoint: {error}"))?;
        let user_agent_public_key = decode_p256dh(&subscription.p256dh)?;
        let user_agent_auth = decode_auth_secret(&subscription.auth)?;
        let vapid_key_pair =
            ES256KeyPair::from_pem(vapid_private_key_pem).map_err(|error| error.to_string())?;
        let payload = simd_json::to_vec(message).map_err(|error| error.to_string())?;
        let push_request = WebPushBuilder::new(endpoint, user_agent_public_key, user_agent_auth)
            .with_vapid(&vapid_key_pair, vapid_subject)
            .build(payload)
            .map_err(|error| error.to_string())?;

        let headers = Headers::new();
        for (name, value) in push_request.headers() {
            headers
                .set(
                    name.as_str(),
                    value.to_str().map_err(|error| error.to_string())?,
                )
                .map_err(|error| error.to_string())?;
        }

        let mut request_init = RequestInit::new();
        request_init.with_method(Method::Post);
        request_init.with_headers(headers);
        request_init.with_body(Some(
            Uint8Array::from(push_request.body().as_slice()).into(),
        ));
        let request = Request::new_with_init(&push_request.uri().to_string(), &request_init)
            .map_err(|error| error.to_string())?;
        let mut response = Fetch::Request(request)
            .send()
            .await
            .map_err(|error| error.to_string())?;
        let status = response.status_code();
        if (200..300).contains(&status) {
            Ok(Some(status))
        } else {
            let body = response.text().await.unwrap_or_default();
            Err(format!(
                "web push endpoint returned status {status}: {body}"
            ))
        }
    }
}

#[event(fetch)]
async fn fetch(mut req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let method = req.method();
    let path = req.path();
    console_log!("{} {}", method, path);

    let allowed_origins = frontend_origins_from_env(&env);
    let request_origin = req.headers().get("Origin").ok().flatten();
    let allowed_origin = resolve_allowed_origin(request_origin.as_deref(), &allowed_origins);
    let requested_method = req
        .headers()
        .get("Access-Control-Request-Method")
        .ok()
        .flatten();
    let requested_headers = req
        .headers()
        .get("Access-Control-Request-Headers")
        .ok()
        .flatten();

    if method == Method::Options {
        return preflight_response(
            request_origin.as_deref(),
            allowed_origin,
            requested_method.as_deref(),
            requested_headers.as_deref(),
        );
    }

    let Some(owner_id) = auth::extract_user(&req) else {
        return with_cors(
            json_with_status(
                &ErrorResponse {
                    error: "unauthorized",
                },
                401,
            )?,
            allowed_origin,
        );
    };

    let repository = RepositoryKind::from_env(&env);
    let clock = SystemClock;

    match route_request(&env, &mut req, &repository, &clock, owner_id).await {
        Ok(response) => with_cors(response, allowed_origin),
        Err(error) => with_cors(application_error_response(error)?, allowed_origin),
    }
}

fn preflight_response(
    request_origin: Option<&str>,
    allowed_origin: Option<&str>,
    requested_method: Option<&str>,
    requested_headers: Option<&str>,
) -> Result<Response> {
    if request_origin.is_some() && allowed_origin.is_none() {
        if let Some(request_origin) = request_origin {
            console_error!("cors preflight denied for origin: {request_origin}");
        }
        return Ok(Response::empty()?.with_status(403));
    }

    let mut response = with_cors(Response::empty()?.with_status(204), allowed_origin)?;

    if let Some(requested_method) = requested_method
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        response
            .headers_mut()
            .set("Access-Control-Allow-Methods", requested_method)?;
    }

    if let Some(requested_headers) = requested_headers
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        response
            .headers_mut()
            .set("Access-Control-Allow-Headers", requested_headers)?;
    }

    Ok(response)
}

fn with_cors(mut response: Response, origin: Option<&str>) -> Result<Response> {
    if let Some(origin) = origin {
        response
            .headers_mut()
            .set("Access-Control-Allow-Origin", origin)?;
        response
            .headers_mut()
            .set("Access-Control-Allow-Credentials", "true")?;
        response.headers_mut().set("Vary", "Origin")?;
    }
    Ok(response)
}

#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    if let Err(error) = run_scheduled(env).await {
        console_error!("scheduled notification processing failed: {error}");
    }
}

#[event(queue)]
async fn queue(
    message_batch: MessageBatch<NotificationJob>,
    env: Env,
    _ctx: Context,
) -> Result<()> {
    let sender = WorkerPushSender::from_env(&env);
    let repository = RepositoryKind::from_env(&env);
    let clock = SystemClock;
    let messages = match message_batch.messages() {
        Ok(messages) => messages,
        Err(error) => {
            console_error!("queue batch decode failed: {error}");
            message_batch.retry_all();
            return Ok(());
        }
    };

    for message in messages {
        match notifications::dispatch(&repository, &clock, message.body().target_id, &sender).await
        {
            Ok(report) => {
                if report.failed > 0 || report.sent == 0 {
                    console_error!(
                        "notification {} sent={} failed={}",
                        report.target_id,
                        report.sent,
                        report.failed
                    );
                }
                message.ack();
            }
            Err(ApplicationError::Repository(_)) => {
                console_error!("queue repository failure for {}: retrying", message.id());
                message.retry();
            }
            Err(error) => {
                console_error!("queue message {} dropped: {error}", message.id());
                message.ack();
            }
        }
    }

    Ok(())
}

#[derive(Serialize)]
struct NotificationPreferencesResponse {
    #[serde(flatten)]
    preferences: cylenclar_domain::NotificationPreferences,
    vapid_public_key: Option<String>,
}

fn vapid_public_key(pem: &str) -> Option<String> {
    use web_push_native::jwt_simple::algorithms::ECDSAP256PublicKeyLike;

    let pair = ES256KeyPair::from_pem(pem).ok()?;
    let point = pair.public_key().public_key().to_bytes_uncompressed();
    Some(general_purpose::URL_SAFE_NO_PAD.encode(point))
}

async fn route_request(
    env: &Env,
    req: &mut Request,
    repository: &RepositoryKind,
    clock: &SystemClock,
    owner_id: cylenclar_domain::UserId,
) -> std::result::Result<Response, ApplicationError> {
    let method = req.method();
    let path = req.path();
    let segments = normalized_segments(&path);

    match (method, segments.as_slice()) {
        (Method::Get, ["session"]) => json_ok(&SessionView { owner_id }),

        (Method::Get, ["events"]) => {
            let query = parse_query::<RangeQuery>(req)?;
            json_ok(&events::list(repository, owner_id, query.from, query.to).await?)
        }
        (Method::Post, ["events"]) => {
            let input = parse_json_body::<EventInput>(req).await?;
            json_ok(&events::create(repository, clock, owner_id, input).await?)
        }
        (Method::Get, ["events", event_id]) => {
            let event_id = parse_event_id(event_id)?;
            json_ok(&events::get(repository, owner_id, event_id).await?)
        }
        (Method::Patch, ["events", event_id]) => {
            let event_id = parse_event_id(event_id)?;
            let input = parse_json_body::<EventInput>(req).await?;
            json_ok(&events::update(repository, clock, owner_id, event_id, input).await?)
        }
        (Method::Patch, ["events", event_id, "action-state"]) => {
            let event_id = parse_event_id(event_id)?;
            let input = parse_json_body::<EventActionStateInput>(req).await?;
            json_ok(
                &events::update_action_state(
                    repository,
                    clock,
                    owner_id,
                    event_id,
                    input.action_state,
                )
                .await?,
            )
        }
        (Method::Delete, ["events", event_id]) => {
            let event_id = parse_event_id(event_id)?;
            events::delete(repository, owner_id, event_id).await?;
            json_ok(&OkResponse { ok: true })
        }

        (Method::Patch, ["action-states", "batch"]) => {
            let input = parse_json_body::<BatchActionStateInput>(req).await?;
            json_ok(&action_states::batch_update(repository, clock, owner_id, input).await?)
        }

        (Method::Get, ["contracts"]) => {
            let contracts: Vec<ContractOverviewView> =
                contracts::list(repository, clock, owner_id).await?;
            json_ok(&contracts)
        }
        (Method::Post, ["contracts"]) => {
            let input = parse_json_body::<ContractInput>(req).await?;
            json_ok(&contracts::create(repository, clock, owner_id, input).await?)
        }
        (Method::Get, ["contracts", contract_id]) => {
            let contract_id = parse_contract_id(contract_id)?;
            json_ok(&contracts::get(repository, clock, owner_id, contract_id).await?)
        }
        (Method::Patch, ["contracts", contract_id]) => {
            let contract_id = parse_contract_id(contract_id)?;
            let input = parse_json_body::<ContractInput>(req).await?;
            json_ok(&contracts::update(repository, clock, owner_id, contract_id, input).await?)
        }
        (Method::Delete, ["contracts", contract_id]) => {
            let contract_id = parse_contract_id(contract_id)?;
            contracts::delete(repository, owner_id, contract_id).await?;
            json_ok(&OkResponse { ok: true })
        }
        (Method::Get, ["contracts", contract_id, "occurrences"]) => {
            let contract_id = parse_contract_id(contract_id)?;
            let occurrences: Vec<ContractOccurrence> =
                contracts::list_occurrences(repository, owner_id, contract_id).await?;
            json_ok(&occurrences)
        }
        (Method::Get, ["contracts", contract_id, "occurrences", occurrence_id]) => {
            let contract_id = parse_contract_id(contract_id)?;
            let occurrence_id = parse_occurrence_id(occurrence_id)?;
            let detail: ContractOccurrenceDetailView =
                contracts::get_occurrence(repository, owner_id, contract_id, occurrence_id).await?;
            json_ok(&detail)
        }
        (
            Method::Patch,
            ["contracts", contract_id, "occurrences", occurrence_id, "action-state"],
        ) => {
            let contract_id = parse_contract_id(contract_id)?;
            let occurrence_id = parse_occurrence_id(occurrence_id)?;
            let input = parse_json_body::<OccurrenceActionStateInput>(req).await?;
            json_ok(
                &contracts::update_occurrence_action_state(
                    repository,
                    clock,
                    owner_id,
                    contract_id,
                    occurrence_id,
                    input.action_state,
                )
                .await?,
            )
        }

        (Method::Get, ["calendar"]) => {
            let query = parse_query::<RangeQuery>(req)?;
            let items: Vec<CalendarItemView> =
                calendar::list(repository, owner_id, query.from, query.to).await?;
            json_ok(&items)
        }
        (Method::Get, ["upcoming"]) => {
            let query = parse_query::<UpcomingQuery>(req)?;
            let items: Vec<UpcomingItemView> =
                upcoming::list(repository, clock, owner_id, query.days.unwrap_or(30)).await?;
            json_ok(&items)
        }
        (Method::Get, ["pending-items"]) => {
            let query = parse_query::<PendingItemsQuery>(req)?;
            let (days_behind, days_ahead) = query.range();
            let items: Vec<PendingItemView> = pending_items::list(
                repository,
                clock,
                owner_id,
                query.status,
                days_behind,
                days_ahead,
            )
            .await?;
            json_ok(&items)
        }
        (Method::Get, ["push-subscriptions"]) => {
            json_ok(&notifications::list_push_subscriptions(repository, owner_id).await?)
        }
        (Method::Post, ["push-subscriptions"]) => {
            let input = parse_json_body::<PushSubscriptionInput>(req).await?;
            json_ok(
                &notifications::add_push_subscription(repository, clock, owner_id, input).await?,
            )
        }
        (Method::Delete, ["push-subscriptions", subscription_id]) => {
            let subscription_id = parse_push_subscription_id(subscription_id)?;
            notifications::remove_push_subscription(repository, owner_id, subscription_id).await?;
            json_ok(&OkResponse { ok: true })
        }

        (Method::Get, ["notification-preferences"]) => {
            let settings: NotificationSettingsView =
                notifications::get_settings(repository, clock, owner_id).await?;
            let public_key = env
                .secret("VAPID_PRIVATE_KEY_PEM")
                .ok()
                .and_then(|pem| vapid_public_key(&pem.to_string()));
            json_ok(&NotificationPreferencesResponse {
                preferences: settings.preferences,
                vapid_public_key: public_key,
            })
        }
        (Method::Put, ["notification-preferences"]) => {
            let input = parse_json_body::<NotificationPreferencesInput>(req).await?;
            json_ok(&notifications::update_preferences(repository, clock, owner_id, input).await?)
        }

        _ => Err(ApplicationError::not_found("route")),
    }
}

async fn run_scheduled(env: Env) -> Result<()> {
    let repository = RepositoryKind::from_env(&env);
    let clock = SystemClock;
    let (auto_complete_report, jobs) = claim_scheduled_jobs(&repository, &clock)
        .await
        .map_err(worker_error)?;
    if auto_complete_report.completed_events > 0 || auto_complete_report.completed_occurrences > 0 {
        console_log!(
            "auto_complete completed_events={} completed_occurrences={}",
            auto_complete_report.completed_events,
            auto_complete_report.completed_occurrences
        );
    }
    if jobs.is_empty() {
        return Ok(());
    }

    match env.queue("cylenclar_notifications") {
        Ok(queue) => queue.send_batch(jobs).await,
        Err(_) => {
            let sender = WorkerPushSender::from_env(&env);
            for job in jobs {
                let report: DispatchReport =
                    notifications::dispatch(&repository, &clock, job.target_id, &sender)
                        .await
                        .map_err(worker_error)?;
                console_log!(
                    "notification {} sent={} failed={}",
                    report.target_id,
                    report.sent,
                    report.failed
                );
            }
            Ok(())
        }
    }
}

async fn claim_scheduled_jobs<R, C>(
    repository: &R,
    clock: &C,
) -> std::result::Result<(auto_complete::AutoCompleteReport, Vec<NotificationJob>), ApplicationError>
where
    R: AutoCompleteReader
        + EventReader
        + EventWriter
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationTargetReader
        + NotificationTargetWriter,
    C: Clock,
{
    let auto_complete_report = auto_complete::run(repository, clock).await?;
    let jobs = notifications::claim_due(repository, clock, 100).await?;
    Ok((auto_complete_report, jobs))
}

fn normalized_segments(path: &str) -> Vec<&str> {
    path.trim_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect()
}

fn parse_event_id(value: &str) -> std::result::Result<EventId, ApplicationError> {
    value.parse().map_err(ApplicationError::from)
}

fn parse_contract_id(value: &str) -> std::result::Result<ContractId, ApplicationError> {
    value.parse().map_err(ApplicationError::from)
}

fn parse_occurrence_id(value: &str) -> std::result::Result<ContractOccurrenceId, ApplicationError> {
    value.parse().map_err(ApplicationError::from)
}

fn parse_push_subscription_id(
    value: &str,
) -> std::result::Result<cylenclar_domain::PushSubscriptionId, ApplicationError> {
    value.parse().map_err(ApplicationError::from)
}

fn worker_error(error: impl std::fmt::Display) -> Error {
    Error::from(error.to_string())
}

async fn parse_json_body<T: DeserializeOwned>(
    req: &mut Request,
) -> std::result::Result<T, ApplicationError> {
    req.json::<T>().await.map_err(invalid_request_body_error)
}

fn parse_query<T: DeserializeOwned>(req: &Request) -> std::result::Result<T, ApplicationError> {
    req.query::<T>().map_err(invalid_query_parameters_error)
}

fn invalid_request_body_error(_error: Error) -> ApplicationError {
    ApplicationError::invalid_input("invalid request body")
}

fn invalid_query_parameters_error(_error: Error) -> ApplicationError {
    ApplicationError::invalid_input("invalid query parameters")
}

fn worker_to_repository_error(error: Error) -> ApplicationError {
    ApplicationError::Repository(error.to_string())
}

fn json_ok<T: Serialize>(value: &T) -> std::result::Result<Response, ApplicationError> {
    Response::from_json(value).map_err(worker_to_repository_error)
}

fn json_with_status<T: Serialize>(value: &T, status: u16) -> Result<Response> {
    Ok(Response::from_json(value)?.with_status(status))
}

fn application_error_response(error: ApplicationError) -> Result<Response> {
    match error {
        ApplicationError::Domain(domain_error) => {
            let message = domain_error.to_string();
            json_with_status(&ErrorResponse { error: &message }, 400)
        }
        ApplicationError::InvalidInput { message } => {
            json_with_status(&ErrorResponse { error: message }, 400)
        }
        ApplicationError::Repository(message) => {
            console_error!("application repository error: {message}");
            json_with_status(
                &ErrorResponse {
                    error: "internal_server_error",
                },
                500,
            )
        }
        ApplicationError::NotFound { .. } => {
            json_with_status(&ErrorResponse { error: "not_found" }, 404)
        }
    }
}

fn decode_p256dh(value: &str) -> std::result::Result<web_push_native::p256::PublicKey, String> {
    let bytes = decode_base64_url(value)?;
    web_push_native::p256::PublicKey::from_sec1_bytes(&bytes).map_err(|error| error.to_string())
}

fn decode_auth_secret(value: &str) -> std::result::Result<WebPushAuth, String> {
    let bytes = decode_base64_url(value)?;
    WebPushAuth::try_from(bytes.as_slice())
        .map_err(|_| "push auth secret must decode to 16 bytes".to_owned())
}

fn decode_base64_url(value: &str) -> std::result::Result<Vec<u8>, String> {
    general_purpose::URL_SAFE_NO_PAD
        .decode(value)
        .or_else(|_| general_purpose::URL_SAFE.decode(value))
        .map_err(|error| error.to_string())
}

fn frontend_origins_from_env(env: &Env) -> Vec<String> {
    let configured_origin = env
        .var("FRONTEND_ORIGIN")
        .ok()
        .map(|value| value.to_string());
    configured_allowed_origins(configured_origin.as_deref())
}

fn configured_allowed_origins(configured_origin: Option<&str>) -> Vec<String> {
    configured_origin
        .into_iter()
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(str::to_owned)
        .collect()
}

fn resolve_allowed_origin<'a>(
    request_origin: Option<&'a str>,
    allowed_origins: &[String],
) -> Option<&'a str> {
    let request_origin = request_origin
        .map(str::trim)
        .filter(|origin| !origin.is_empty())?;

    if allowed_origins
        .iter()
        .any(|allowed_origin| allowed_origin == request_origin)
    {
        return Some(request_origin);
    }

    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn browser_subscription_uses_the_uncompressed_public_key_of_the_push_signer() {
        use base64::Engine as _;
        use web_push_native::jwt_simple::algorithms::ES256PublicKey;

        let signer = super::ES256KeyPair::generate();
        let encoded = super::vapid_public_key(&signer.to_pem().unwrap()).unwrap();
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .unwrap();
        assert_eq!(bytes.len(), 65);
        assert_eq!(bytes[0], 4);
        assert_eq!(
            ES256PublicKey::from_bytes(&bytes).unwrap().to_bytes(),
            signer.public_key().to_bytes()
        );
    }

    use super::{
        claim_scheduled_jobs, configured_allowed_origins, invalid_query_parameters_error,
        invalid_request_body_error, resolve_allowed_origin,
    };
    use cylenclar_application::{
        ApplicationError, Clock, EventReader, EventWriter, NotificationTargetReader,
        NotificationTargetWriter,
    };
    use cylenclar_domain::{
        EventActionState, EventKind, LocalDateTime, NotificationPreferences, NotificationSourceId,
        OrdinaryEvent, TimezoneId, UserId, UtcDateTime,
    };
    use cylenclar_infrastructure::SharedMemoryRepository;
    use worker::Error;

    #[derive(Clone, Copy)]
    struct FixedClock {
        now: UtcDateTime,
    }

    impl Clock for FixedClock {
        fn now(&self) -> UtcDateTime {
            self.now
        }
    }

    fn fixed_clock(now: &str) -> FixedClock {
        FixedClock {
            now: UtcDateTime::parse(now).unwrap(),
        }
    }

    fn sample_event(
        owner_id: UserId,
        title: &str,
        local_at: &str,
        now: UtcDateTime,
    ) -> OrdinaryEvent {
        OrdinaryEvent::new(
            owner_id,
            title,
            None,
            EventKind::Deadline,
            LocalDateTime::parse(local_at).unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(24 * 60), // 24 hours before
            now,
        )
        .unwrap()
    }

    #[test]
    fn configured_allowed_origins_returns_empty_when_env_is_missing() {
        assert!(configured_allowed_origins(None).is_empty());
    }

    #[test]
    fn configured_allowed_origins_supports_comma_separated_allowlists() {
        assert_eq!(
            configured_allowed_origins(Some("https://cylenclar.pages.dev, http://localhost:5173")),
            vec![
                "https://cylenclar.pages.dev".to_owned(),
                "http://localhost:5173".to_owned(),
            ]
        );
    }

    #[test]
    fn resolve_allowed_origin_only_returns_exact_matches() {
        let allowed_origins = vec![
            "https://cylenclar.pages.dev".to_owned(),
            "http://localhost:5173".to_owned(),
        ];

        assert_eq!(
            resolve_allowed_origin(Some("https://cylenclar.pages.dev"), &allowed_origins),
            Some("https://cylenclar.pages.dev")
        );
        assert_eq!(
            resolve_allowed_origin(Some("https://example.com"), &allowed_origins),
            None
        );
    }

    #[test]
    fn invalid_request_body_error_maps_to_bad_request() {
        let actual = invalid_request_body_error(Error::from("bad json"));

        assert_eq!(
            actual,
            ApplicationError::InvalidInput {
                message: "invalid request body",
            }
        );
    }

    #[test]
    fn invalid_query_parameters_error_maps_to_bad_request() {
        let actual = invalid_query_parameters_error(Error::from("bad query"));

        assert_eq!(
            actual,
            ApplicationError::InvalidInput {
                message: "invalid query parameters",
            }
        );
    }

    #[tokio::test]
    async fn claim_scheduled_jobs_auto_completes_expired_events_before_claiming_notifications() {
        let repository = SharedMemoryRepository::default();
        let creation_clock = fixed_clock("2026-03-05T00:00:00Z");
        let run_clock = fixed_clock("2026-03-10T00:00:00Z");
        let owner_id = UserId::new();
        let event = sample_event(
            owner_id,
            "Expired",
            "2026-03-08T09:00:00",
            creation_clock.now(),
        );
        let target = event
            .notification_target(
                &NotificationPreferences::default_for(owner_id),
                creation_clock.now(),
            )
            .unwrap()
            .unwrap();
        EventWriter::save_event(&repository, &event).await.unwrap();
        NotificationTargetWriter::replace_notification_targets(
            &repository,
            owner_id,
            NotificationSourceId::OrdinaryEvent(event.id),
            vec![target],
        )
        .await
        .unwrap();

        let due_targets = NotificationTargetReader::list_due_notification_targets(
            &repository,
            run_clock.now(),
            100,
        )
        .await
        .unwrap();
        assert_eq!(due_targets.len(), 1);

        let (report, jobs) = claim_scheduled_jobs(&repository, &run_clock).await.unwrap();

        assert_eq!(report.completed_events, 1);
        assert!(jobs.is_empty());
        assert_eq!(
            EventReader::get_event(&repository, owner_id, event.id)
                .await
                .unwrap()
                .unwrap()
                .action_state,
            EventActionState::Completed
        );
    }

    #[tokio::test]
    async fn claim_scheduled_jobs_keeps_due_notifications_for_future_events() {
        let repository = SharedMemoryRepository::default();
        let creation_clock = fixed_clock("2026-03-05T00:00:00Z");
        let run_clock = fixed_clock("2026-03-10T00:00:00Z");
        let owner_id = UserId::new();
        let event = sample_event(
            owner_id,
            "Upcoming",
            "2026-03-11T09:00:00",
            creation_clock.now(),
        );
        let target = event
            .notification_target(
                &NotificationPreferences::default_for(owner_id),
                creation_clock.now(),
            )
            .unwrap()
            .unwrap();
        EventWriter::save_event(&repository, &event).await.unwrap();
        NotificationTargetWriter::replace_notification_targets(
            &repository,
            owner_id,
            NotificationSourceId::OrdinaryEvent(event.id),
            vec![target],
        )
        .await
        .unwrap();

        let due_targets = NotificationTargetReader::list_due_notification_targets(
            &repository,
            run_clock.now(),
            100,
        )
        .await
        .unwrap();
        assert_eq!(due_targets.len(), 1);

        let (report, jobs) = claim_scheduled_jobs(&repository, &run_clock).await.unwrap();

        assert_eq!(report.completed_events, 0);
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            EventReader::get_event(&repository, owner_id, event.id)
                .await
                .unwrap()
                .unwrap()
                .action_state,
            EventActionState::Pending
        );
    }
}
