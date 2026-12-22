ALTER TABLE categories ADD COLUMN attribute_fields jsonb NOT NULL DEFAULT '[]'::jsonb;
ALTER TABLE categories ADD CONSTRAINT categories_attribute_fields_array_ck
    CHECK (jsonb_typeof(attribute_fields) = 'array');

UPDATE categories c
SET attribute_fields = COALESCE((
    SELECT jsonb_agg(jsonb_build_object(
        'key', p.key,
        'label', COALESCE(p.value->>'title', p.key),
        'type', CASE
            WHEN p.value ? 'enum' THEN 'choice'
            WHEN p.value->>'type' = 'integer' THEN 'integer'
            WHEN p.value->>'type' = 'number' THEN 'number'
            WHEN p.value->>'type' = 'boolean' THEN 'boolean'
            ELSE 'text'
        END,
        'required', COALESCE((c.attribute_schema->'required') ? p.key, false),
        'options', CASE WHEN p.value ? 'enum' THEN p.value->'enum' ELSE '[]'::jsonb END
    ) ORDER BY p.key)
    FROM jsonb_each(COALESCE(c.attribute_schema->'properties', '{}'::jsonb)) AS p
), '[]'::jsonb)
WHERE c.attribute_fields = '[]'::jsonb
  AND jsonb_typeof(c.attribute_schema->'properties') = 'object';
