use cylenclar_domain::UserId;
use worker::Request;

const AUTHENTICATED_USER_ID_HEADER: &str = "x-authenticated-user-id";

pub fn extract_user(req: &Request) -> Option<UserId> {
    req.headers()
        .get(AUTHENTICATED_USER_ID_HEADER)
        .ok()
        .flatten()
        .and_then(|v| parse_user_id_header(&v))
}

fn parse_user_id_header(value: &str) -> Option<UserId> {
    value.parse::<UserId>().ok()
}

#[cfg(test)]
mod tests {
    use super::parse_user_id_header;
    use base64::Engine;
    use cylenclar_domain::UserId;

    #[test]
    fn parse_user_id_header_accepts_uuid() {
        let user_id = UserId::new();

        assert_eq!(parse_user_id_header(&user_id.to_string()), Some(user_id));
    }

    #[test]
    fn parse_user_id_header_rejects_non_uuid() {
        assert_eq!(
            parse_user_id_header(
                &base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("not-a-user-id")
            ),
            None
        );
    }
}
