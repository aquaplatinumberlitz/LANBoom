-- GM role flag on accounts; defaults to 0 for all existing and new accounts.
ALTER TABLE accounts ADD COLUMN is_gm INTEGER NOT NULL DEFAULT 0 CHECK (is_gm IN (0, 1));
