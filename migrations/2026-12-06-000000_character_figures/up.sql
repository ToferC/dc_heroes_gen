-- The silhouette shown for a character without an image.
CREATE TYPE figures AS ENUM ('slight_male', 'slight_female', 'muscular_male', 'muscular_female');
ALTER TABLE characters ADD COLUMN figure figures NOT NULL DEFAULT 'muscular_male';
