-- Validate every old schedule before replacing any of them. NULL means no price.
CREATE TABLE pricing_migration (
    contract_id TEXT PRIMARY KEY,
    valid INTEGER NOT NULL CHECK (valid = 1),
    pricing TEXT NOT NULL CHECK (
        json_type(pricing, '$.limited') IS 'array'
        AND json_type(pricing, '$.ongoing') IS 'object'
    )
) STRICT;

INSERT INTO pricing_migration (contract_id, valid, pricing)
SELECT id,
    json_type(pricing_schedule) = 'array'
    AND json_array_length(pricing_schedule) > 0
    AND NOT EXISTS (
        SELECT 1 FROM json_each(pricing_schedule) AS phase
        WHERE json_type(phase.value, '$.amount') IS NOT 'text'
           OR (SELECT count(*) FROM json_each(phase.value)) <> 3
           OR json_extract(phase.value, '$.amount') = ''
           OR json_extract(phase.value, '$.amount') GLOB '*[^0-9.-]*'
           OR NOT json_valid(json_extract(phase.value, '$.amount'))
           OR coalesce(json_extract(phase.value, '$.currency'), '') NOT IN (
               'JPY','USD','EUR','GBP','KRW','CNY','TWD','HKD','SGD','AUD','CAD','CHF',
               'THB','INR','NZD','SEK','NOK','DKK','MXN','BRL','PHP','IDR','MYR','VND'
           )
           OR CASE WHEN phase.key = json_array_length(pricing_schedule) - 1
              THEN json_extract(phase.value, '$.duration.type') IS NOT 'ongoing'
              ELSE json_extract(phase.value, '$.duration.type') IS NOT 'limited'
                OR json_type(phase.value, '$.duration.cycles') IS NOT 'integer'
                OR json_extract(phase.value, '$.duration.cycles') NOT BETWEEN 1 AND 4294967295
              END
    ),
    json_object(
        'limited', json((
            SELECT json_group_array(json_object(
                'price', json_remove(value, '$.duration'),
                'cycles', json_extract(value, '$.duration.cycles')
            ))
            FROM (
                SELECT value FROM json_each(pricing_schedule)
                WHERE key < json_array_length(pricing_schedule) - 1
                ORDER BY key
            )
        )),
        'ongoing', json_remove(json_extract(pricing_schedule, '$[#-1]'), '$.duration')
    )
FROM contracts WHERE pricing_schedule IS NOT NULL;

UPDATE contracts SET pricing_schedule = pricing_migration.pricing
FROM pricing_migration WHERE contracts.id = pricing_migration.contract_id;
DROP TABLE pricing_migration;
