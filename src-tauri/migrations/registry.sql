CREATE TABLE vaults (
    id TEXT PRIMARY KEY NOT NULL,
    path TEXT NOT NULL UNIQUE
) STRICT;

CREATE TABLE app_state (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    active_vault_id TEXT NOT NULL REFERENCES vaults(id)
) STRICT;
