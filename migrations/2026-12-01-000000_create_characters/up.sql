CREATE TABLE characters (
    id UUID NOT NULL DEFAULT gen_random_uuid() PRIMARY KEY,
    owner_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    slug VARCHAR(128) NOT NULL UNIQUE,
    name VARCHAR(128) NOT NULL,
    alter_ego VARCHAR(128) NOT NULL DEFAULT '',
    motivation VARCHAR(128) NOT NULL DEFAULT '',
    occupation VARCHAR(128) NOT NULL DEFAULT '',
    background TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    personality TEXT NOT NULL DEFAULT '',
    budget INT NOT NULL DEFAULT 500 CHECK (budget >= 0),
    -- Hero Points for play; NULL means those left unspent after design.
    hero_points INT CHECK (hero_points >= 0),
    image_url VARCHAR(512),
    wealth INT NOT NULL DEFAULT 0 CHECK (wealth >= 0),
    dexterity INT NOT NULL DEFAULT 2 CHECK (dexterity >= 0),
    strength INT NOT NULL DEFAULT 2 CHECK (strength >= 0),
    body INT NOT NULL DEFAULT 2 CHECK (body >= 0),
    intelligence INT NOT NULL DEFAULT 2 CHECK (intelligence >= 0),
    will INT NOT NULL DEFAULT 2 CHECK (will >= 0),
    mind INT NOT NULL DEFAULT 2 CHECK (mind >= 0),
    influence INT NOT NULL DEFAULT 2 CHECK (influence >= 0),
    aura INT NOT NULL DEFAULT 2 CHECK (aura >= 0),
    spirit INT NOT NULL DEFAULT 2 CHECK (spirit >= 0),
    public BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMP NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE INDEX characters_owner_id_idx ON characters (owner_id);

CREATE TYPE trait_kinds AS ENUM ('power', 'skill', 'advantage', 'drawback');

-- Powers, skills, advantages and drawbacks picked from the rules catalog.
CREATE TABLE traits (
    id UUID NOT NULL DEFAULT gen_random_uuid() PRIMARY KEY,
    character_id UUID NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    kind trait_kinds NOT NULL,
    name VARCHAR(128) NOT NULL,
    aps INT NOT NULL DEFAULT 0 CHECK (aps >= 0),
    linked BOOLEAN NOT NULL DEFAULT false,
    level VARCHAR(128),
    value INT,
    -- Bonuses and limitations: [{"name", "level", "value"}]
    modifiers JSONB NOT NULL DEFAULT '[]',
    -- Subskills bought on their own; empty buys the whole Skill.
    subskills TEXT[] NOT NULL DEFAULT '{}',
    notes TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMP NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE INDEX traits_character_id_idx ON traits (character_id);

-- Gadget designs (rules::gadget::GadgetDesign) owned by a character.
CREATE TABLE gadgets (
    id UUID NOT NULL DEFAULT gen_random_uuid() PRIMARY KEY,
    character_id UUID NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    design JSONB NOT NULL,
    created_at TIMESTAMP NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE INDEX gadgets_character_id_idx ON gadgets (character_id);
