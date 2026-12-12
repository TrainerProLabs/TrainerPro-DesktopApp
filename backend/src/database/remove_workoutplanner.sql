-- The provider's URL and Basic Auth credentials lived in plain settings, both
-- in the `sources` blob and in the pre-blob `planner` key.
UPDATE settings SET value = json_remove(value, '$.planner')
WHERE key = 'sources' AND json_valid(value);
DELETE FROM settings WHERE key = 'planner';

DELETE FROM source_cache WHERE source = 'planner';

-- Workouts already ridden stay in the Library as editable local copies; with
-- the provider gone, nothing would refresh them or accept an edit there.
UPDATE workout_definitions SET origin = NULL, origin_id = NULL, origin_ref = NULL
WHERE origin = 'planner';
