-- Damage taken in play, per Resistance Attribute track (Current Condition = APs - damage).
ALTER TABLE characters
    ADD COLUMN body_damage INT NOT NULL DEFAULT 0 CHECK (body_damage BETWEEN 0 AND 1000),
    ADD COLUMN mind_damage INT NOT NULL DEFAULT 0 CHECK (mind_damage BETWEEN 0 AND 1000),
    ADD COLUMN spirit_damage INT NOT NULL DEFAULT 0 CHECK (spirit_damage BETWEEN 0 AND 1000);
