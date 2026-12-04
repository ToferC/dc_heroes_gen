-- A character's updated_at follows changes to its design: its own row (except play state,
-- set apart in the app) and its traits and gadgets.
CREATE FUNCTION touch_character() RETURNS trigger AS $$
BEGIN
    UPDATE characters SET updated_at = NOW()
    WHERE id = COALESCE(NEW.character_id, OLD.character_id);
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER touch_character AFTER INSERT OR UPDATE OR DELETE ON traits
    FOR EACH ROW EXECUTE FUNCTION touch_character();
CREATE TRIGGER touch_character AFTER INSERT OR UPDATE OR DELETE ON gadgets
    FOR EACH ROW EXECUTE FUNCTION touch_character();
