-- app146_revision_v2: all data is fictional, in-memory/temp only.
-- Engine API callers must set Database.setTriggers(true) before writes.
-- sqlite3 callers may run this whole script; failed assertions violate CHECK.
-- No consumer migration or real application state is touched.

CREATE TABLE jobs(
          id TEXT PRIMARY KEY, number INTEGER NOT NULL, service_id TEXT NOT NULL, customer_id TEXT NOT NULL,
          group_id TEXT, payer_rule TEXT NOT NULL, context TEXT NOT NULL DEFAULT 'stay', stay_id TEXT,
          trip_id TEXT, parent_job_id TEXT, kind TEXT NOT NULL DEFAULT 'job', quote_id TEXT,
          inputs_json TEXT NOT NULL DEFAULT '{}', open_request_text TEXT NOT NULL DEFAULT '',
          scoping_notes TEXT NOT NULL DEFAULT '', price_json TEXT NOT NULL, shares_json TEXT NOT NULL DEFAULT '[]',
          approved_price_ceiling INTEGER, window_json TEXT, change_rules_json TEXT NOT NULL,
          status_steps_json TEXT NOT NULL, state TEXT NOT NULL, substate TEXT, payment_state TEXT NOT NULL DEFAULT 'none',
          handover TEXT, assignee_person_id TEXT, assignee_kind TEXT, assigned_at TEXT, eta_at TEXT,
          location_json TEXT, photos_json TEXT NOT NULL DEFAULT '[]', courier_observations TEXT NOT NULL DEFAULT '',
          minutes_scoping INTEGER NOT NULL DEFAULT 0, minutes_execution INTEGER NOT NULL DEFAULT 0,
          timer_json TEXT, gear_json TEXT, shopping_json TEXT, rating INTEGER, rating_comment TEXT,
          tip INTEGER NOT NULL DEFAULT 0, labels_json TEXT NOT NULL DEFAULT '[]', fedex_confirmation TEXT,
          dropoff_location_json TEXT, lane_id TEXT, declared_value INTEGER NOT NULL DEFAULT 0,
          storage_json TEXT, source TEXT NOT NULL DEFAULT 'app', idempotency_key TEXT,
          weather_hold_json TEXT, cancelled_json TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
          done_at TEXT, source_ref TEXT
        ) STRICT;
CREATE UNIQUE INDEX jobs_number ON jobs(number);

CREATE TABLE quotes(
          id TEXT PRIMARY KEY, service_id TEXT NOT NULL, customer_id TEXT NOT NULL, group_id TEXT,
          payer_rule TEXT NOT NULL, context TEXT NOT NULL DEFAULT 'stay', stay_id TEXT, trip_id TEXT,
          inputs_json TEXT NOT NULL DEFAULT '{}', draft INTEGER NOT NULL DEFAULT 0, step INTEGER NOT NULL DEFAULT 0,
          price_json TEXT, shares_json TEXT NOT NULL DEFAULT '[]', window_json TEXT, change_rules_json TEXT,
          expedite_required INTEGER NOT NULL DEFAULT 0, confirmed_at TEXT, promo_code TEXT,
          price_version_id TEXT, source TEXT NOT NULL DEFAULT 'app', expires_at TEXT, accepted_job_id TEXT,
          created_at TEXT NOT NULL, updated_at TEXT NOT NULL
        ) STRICT;

-- Reduced legacy tables used by the separate confirmation SQL example.
CREATE TABLE people(id TEXT PRIMARY KEY, active INTEGER NOT NULL, admin INTEGER NOT NULL DEFAULT 0, customer_id TEXT) STRICT;
CREATE TABLE roles(person_id TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY(person_id, role)) STRICT;
CREATE TABLE groups(id TEXT PRIMARY KEY) STRICT;
CREATE TABLE group_members(group_id TEXT NOT NULL, customer_id TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY(group_id, customer_id)) STRICT;
CREATE TABLE threads(id TEXT PRIMARY KEY, customer_id TEXT NOT NULL, job_id TEXT, claimed_by TEXT) STRICT;
CREATE TABLE audit(id TEXT PRIMARY KEY, seq INTEGER NOT NULL UNIQUE, at TEXT NOT NULL, principal TEXT NOT NULL, scope TEXT NOT NULL, active_role TEXT NOT NULL, action TEXT NOT NULL, target TEXT NOT NULL, idempotency_key TEXT, before_json TEXT, after_json TEXT) STRICT;
CREATE TABLE job_events(id TEXT PRIMARY KEY, job_id TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL, from_state TEXT, to_state TEXT, substate TEXT, phase TEXT, note TEXT NOT NULL DEFAULT '', photos_json TEXT NOT NULL DEFAULT '[]', principal TEXT NOT NULL, active_role TEXT NOT NULL, at TEXT NOT NULL, UNIQUE(job_id, seq)) STRICT;
CREATE TABLE events(id TEXT PRIMARY KEY, seq INTEGER NOT NULL UNIQUE, at TEXT NOT NULL, kind TEXT NOT NULL, job_id TEXT, thread_id TEXT, customer_id TEXT, destination_id TEXT, service_id TEXT, channel TEXT, payload_json TEXT NOT NULL DEFAULT '{}') STRICT;
CREATE TABLE fixture_assertions(name TEXT PRIMARY KEY, ok INTEGER NOT NULL CHECK(ok = 1)) STRICT;
CREATE TABLE fixture_saved(name TEXT PRIMARY KEY, revision INTEGER NOT NULL) STRICT;

INSERT INTO jobs(id, number, service_id, customer_id, payer_rule, price_json, change_rules_json, status_steps_json, state, created_at, updated_at) VALUES ('job_live', 90001, 'svc_fixture', 'cus_fixture', 'each_own', '{}', '{}', '[]', 'booked', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO quotes(id, service_id, customer_id, payer_rule, draft, created_at, updated_at) VALUES ('quote_live', 'svc_fixture', 'cus_fixture', 'each_own', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');

BEGIN IMMEDIATE;
CREATE TABLE resource_revisions(
  kind TEXT NOT NULL CHECK(kind IN ('job', 'quote')),
  resource_id TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  deleted INTEGER NOT NULL DEFAULT 0 CHECK(deleted IN (0, 1)),
  PRIMARY KEY(kind, resource_id)
) STRICT;
INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
SELECT 'job', id, 0, 0 FROM jobs;
INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
SELECT 'quote', id, 0, 0 FROM quotes;

CREATE TRIGGER context_jobs_insert AFTER INSERT ON jobs
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'job' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('job', NEW.id, 0, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_jobs_update AFTER UPDATE ON jobs
WHEN OLD.id IS NOT NEW.id
  OR OLD.number IS NOT NEW.number
  OR OLD.service_id IS NOT NEW.service_id
  OR OLD.customer_id IS NOT NEW.customer_id
  OR OLD.group_id IS NOT NEW.group_id
  OR OLD.payer_rule IS NOT NEW.payer_rule
  OR OLD.context IS NOT NEW.context
  OR OLD.stay_id IS NOT NEW.stay_id
  OR OLD.trip_id IS NOT NEW.trip_id
  OR OLD.parent_job_id IS NOT NEW.parent_job_id
  OR OLD.kind IS NOT NEW.kind
  OR OLD.quote_id IS NOT NEW.quote_id
  OR OLD.inputs_json IS NOT NEW.inputs_json
  OR OLD.open_request_text IS NOT NEW.open_request_text
  OR OLD.scoping_notes IS NOT NEW.scoping_notes
  OR OLD.price_json IS NOT NEW.price_json
  OR OLD.shares_json IS NOT NEW.shares_json
  OR OLD.approved_price_ceiling IS NOT NEW.approved_price_ceiling
  OR OLD.window_json IS NOT NEW.window_json
  OR OLD.change_rules_json IS NOT NEW.change_rules_json
  OR OLD.status_steps_json IS NOT NEW.status_steps_json
  OR OLD.state IS NOT NEW.state
  OR OLD.substate IS NOT NEW.substate
  OR OLD.payment_state IS NOT NEW.payment_state
  OR OLD.handover IS NOT NEW.handover
  OR OLD.assignee_person_id IS NOT NEW.assignee_person_id
  OR OLD.assignee_kind IS NOT NEW.assignee_kind
  OR OLD.assigned_at IS NOT NEW.assigned_at
  OR OLD.eta_at IS NOT NEW.eta_at
  OR OLD.location_json IS NOT NEW.location_json
  OR OLD.photos_json IS NOT NEW.photos_json
  OR OLD.courier_observations IS NOT NEW.courier_observations
  OR OLD.minutes_scoping IS NOT NEW.minutes_scoping
  OR OLD.minutes_execution IS NOT NEW.minutes_execution
  OR OLD.timer_json IS NOT NEW.timer_json
  OR OLD.gear_json IS NOT NEW.gear_json
  OR OLD.shopping_json IS NOT NEW.shopping_json
  OR OLD.rating IS NOT NEW.rating
  OR OLD.rating_comment IS NOT NEW.rating_comment
  OR OLD.tip IS NOT NEW.tip
  OR OLD.labels_json IS NOT NEW.labels_json
  OR OLD.fedex_confirmation IS NOT NEW.fedex_confirmation
  OR OLD.dropoff_location_json IS NOT NEW.dropoff_location_json
  OR OLD.lane_id IS NOT NEW.lane_id
  OR OLD.declared_value IS NOT NEW.declared_value
  OR OLD.storage_json IS NOT NEW.storage_json
  OR OLD.source IS NOT NEW.source
  OR OLD.idempotency_key IS NOT NEW.idempotency_key
  OR OLD.weather_hold_json IS NOT NEW.weather_hold_json
  OR OLD.cancelled_json IS NOT NEW.cancelled_json
  OR OLD.created_at IS NOT NEW.created_at
  OR OLD.updated_at IS NOT NEW.updated_at
  OR OLD.done_at IS NOT NEW.done_at
  OR OLD.source_ref IS NOT NEW.source_ref
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'job' AND resource_id = OLD.id AND OLD.id IS NOT NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    SELECT 'job', OLD.id, 1, 1 WHERE OLD.id IS NOT NEW.id
    ON CONFLICT(kind, resource_id) DO NOTHING;
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'job' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('job', NEW.id, 1, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_jobs_delete AFTER DELETE ON jobs
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'job' AND resource_id = OLD.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('job', OLD.id, 1, 1)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_quotes_insert AFTER INSERT ON quotes
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'quote' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('quote', NEW.id, 0, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_quotes_update AFTER UPDATE ON quotes
WHEN OLD.id IS NOT NEW.id
  OR OLD.service_id IS NOT NEW.service_id
  OR OLD.customer_id IS NOT NEW.customer_id
  OR OLD.group_id IS NOT NEW.group_id
  OR OLD.payer_rule IS NOT NEW.payer_rule
  OR OLD.context IS NOT NEW.context
  OR OLD.stay_id IS NOT NEW.stay_id
  OR OLD.trip_id IS NOT NEW.trip_id
  OR OLD.inputs_json IS NOT NEW.inputs_json
  OR OLD.draft IS NOT NEW.draft
  OR OLD.step IS NOT NEW.step
  OR OLD.price_json IS NOT NEW.price_json
  OR OLD.shares_json IS NOT NEW.shares_json
  OR OLD.window_json IS NOT NEW.window_json
  OR OLD.change_rules_json IS NOT NEW.change_rules_json
  OR OLD.expedite_required IS NOT NEW.expedite_required
  OR OLD.confirmed_at IS NOT NEW.confirmed_at
  OR OLD.promo_code IS NOT NEW.promo_code
  OR OLD.price_version_id IS NOT NEW.price_version_id
  OR OLD.source IS NOT NEW.source
  OR OLD.expires_at IS NOT NEW.expires_at
  OR OLD.accepted_job_id IS NOT NEW.accepted_job_id
  OR OLD.created_at IS NOT NEW.created_at
  OR OLD.updated_at IS NOT NEW.updated_at
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'quote' AND resource_id = OLD.id AND OLD.id IS NOT NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    SELECT 'quote', OLD.id, 1, 1 WHERE OLD.id IS NOT NEW.id
    ON CONFLICT(kind, resource_id) DO NOTHING;
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'quote' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('quote', NEW.id, 1, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_quotes_delete AFTER DELETE ON quotes
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'quote' AND resource_id = OLD.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('quote', OLD.id, 1, 1)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TABLE pending_actions(
  id TEXT PRIMARY KEY,
  schema_version INTEGER NOT NULL DEFAULT 1 CHECK(schema_version > 0),
  principal TEXT NOT NULL,
  active_role TEXT NOT NULL CHECK(active_role IN ('customer', 'courier', 'ops')),
  customer_id TEXT,
  thread_id TEXT,
  resource_kind TEXT NOT NULL CHECK(resource_kind IN ('job', 'quote')),
  resource_id TEXT NOT NULL,
  expected_revision INTEGER NOT NULL CHECK(expected_revision >= 0),
  operation TEXT NOT NULL,
  change_json TEXT NOT NULL,
  approval_kind TEXT NOT NULL,
  approval_reference TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending', 'applied', 'superseded')),
  applied_revision INTEGER,
  superseded_revision INTEGER,
  superseded_reason TEXT,
  outcome_reference TEXT,
  created_at TEXT NOT NULL,
  decided_at TEXT
) STRICT;
CREATE INDEX pending_actions_resource ON pending_actions(resource_kind, resource_id, state);
CREATE INDEX pending_actions_actor ON pending_actions(principal, active_role, state);
COMMIT;

-- job conflict-action and tombstone regression.
INSERT INTO fixture_assertions(name, ok) VALUES ('job_backfill', (SELECT revision = 0 AND deleted = 0 FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
UPDATE jobs SET source = 'first' WHERE id = 'job_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_live_replace', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live';
INSERT OR REPLACE INTO jobs(id, number, service_id, customer_id, payer_rule, price_json, change_rules_json, status_steps_json, state, created_at, updated_at) VALUES ('job_live', 90001, 'svc_fixture', 'cus_fixture', 'each_own', '{}', '{}', '[]', 'booked', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('job_live_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_live_replace') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_delete', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live';
DELETE FROM jobs WHERE id = 'job_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('job_delete', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_delete') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('job_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_dead_replace', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live';
INSERT OR REPLACE INTO jobs(id, number, service_id, customer_id, payer_rule, price_json, change_rules_json, status_steps_json, state, created_at, updated_at) VALUES ('job_live', 90001, 'svc_fixture', 'cus_fixture', 'each_own', '{}', '{}', '[]', 'booked', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('job_dead_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_dead_replace') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('job_replaced_live', (SELECT deleted = 0 FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
DELETE FROM jobs WHERE id = 'job_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_reinsert', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live';
INSERT INTO jobs(id, number, service_id, customer_id, payer_rule, price_json, change_rules_json, status_steps_json, state, created_at, updated_at) VALUES ('job_live', 90001, 'svc_fixture', 'cus_fixture', 'each_own', '{}', '{}', '[]', 'booked', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('job_reinsert', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_reinsert') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT INTO jobs(id, number, service_id, customer_id, payer_rule, price_json, change_rules_json, status_steps_json, state, created_at, updated_at) VALUES ('job_dead', 90002, 'svc_fixture', 'cus_fixture', 'each_own', '{}', '{}', '[]', 'booked', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE jobs SET source = 'previous identity' WHERE id = 'job_dead';
DELETE FROM jobs WHERE id = 'job_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_pk_old', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_pk_new', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_dead';
UPDATE jobs SET id = 'job_dead' WHERE id = 'job_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('job_pk_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_pk_old') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('job_pk_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_pk_new') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('job_pk_old_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_live'));
INSERT INTO jobs(id, number, service_id, customer_id, payer_rule, price_json, change_rules_json, status_steps_json, state, created_at, updated_at) VALUES ('job_victim', 90003, 'svc_fixture', 'cus_fixture', 'each_own', '{}', '{}', '[]', 'booked', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE jobs SET source = 'victim1' WHERE id = 'job_victim';
UPDATE jobs SET source = 'victim2' WHERE id = 'job_victim';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_update_replace_old', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_update_replace_new', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim';
UPDATE OR REPLACE jobs SET id = 'job_victim' WHERE id = 'job_dead';
INSERT INTO fixture_assertions(name, ok) VALUES ('job_update_replace_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_update_replace_old') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('job_update_replace_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_update_replace_new') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_ordinary_update_replace', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim';
UPDATE OR REPLACE jobs SET source = 'changed again' WHERE id = 'job_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('job_ordinary_update_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'job_ordinary_update_replace') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'job_noop', revision FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim';
UPDATE OR REPLACE jobs SET source = source, group_id = group_id WHERE id = 'job_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('job_noop', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'job_noop') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim'));
BEGIN IMMEDIATE;
UPDATE jobs SET source = 'rolled back' WHERE id = 'job_victim';
ROLLBACK;
INSERT INTO fixture_assertions(name, ok) VALUES ('job_rollback', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'job_noop') FROM resource_revisions WHERE kind = 'job' AND resource_id = 'job_victim'));

-- quote conflict-action and tombstone regression.
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_backfill', (SELECT revision = 0 AND deleted = 0 FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
UPDATE quotes SET source = 'first' WHERE id = 'quote_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_live_replace', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live';
INSERT OR REPLACE INTO quotes(id, service_id, customer_id, payer_rule, draft, created_at, updated_at) VALUES ('quote_live', 'svc_fixture', 'cus_fixture', 'each_own', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_live_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_live_replace') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_delete', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live';
DELETE FROM quotes WHERE id = 'quote_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_delete', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_delete') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_dead_replace', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live';
INSERT OR REPLACE INTO quotes(id, service_id, customer_id, payer_rule, draft, created_at, updated_at) VALUES ('quote_live', 'svc_fixture', 'cus_fixture', 'each_own', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_dead_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_dead_replace') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_replaced_live', (SELECT deleted = 0 FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
DELETE FROM quotes WHERE id = 'quote_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_reinsert', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live';
INSERT INTO quotes(id, service_id, customer_id, payer_rule, draft, created_at, updated_at) VALUES ('quote_live', 'svc_fixture', 'cus_fixture', 'each_own', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_reinsert', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_reinsert') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT INTO quotes(id, service_id, customer_id, payer_rule, draft, created_at, updated_at) VALUES ('quote_dead', 'svc_fixture', 'cus_fixture', 'each_own', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE quotes SET source = 'previous identity' WHERE id = 'quote_dead';
DELETE FROM quotes WHERE id = 'quote_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_pk_old', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_pk_new', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_dead';
UPDATE quotes SET id = 'quote_dead' WHERE id = 'quote_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_pk_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_pk_old') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_pk_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_pk_new') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_pk_old_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_live'));
INSERT INTO quotes(id, service_id, customer_id, payer_rule, draft, created_at, updated_at) VALUES ('quote_victim', 'svc_fixture', 'cus_fixture', 'each_own', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE quotes SET source = 'victim1' WHERE id = 'quote_victim';
UPDATE quotes SET source = 'victim2' WHERE id = 'quote_victim';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_update_replace_old', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_update_replace_new', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim';
UPDATE OR REPLACE quotes SET id = 'quote_victim' WHERE id = 'quote_dead';
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_update_replace_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_update_replace_old') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_update_replace_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_update_replace_new') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_ordinary_update_replace', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim';
UPDATE OR REPLACE quotes SET source = 'changed again' WHERE id = 'quote_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_ordinary_update_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'quote_ordinary_update_replace') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'quote_noop', revision FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim';
UPDATE OR REPLACE quotes SET source = source, group_id = group_id WHERE id = 'quote_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_noop', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'quote_noop') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim'));
BEGIN IMMEDIATE;
UPDATE quotes SET source = 'rolled back' WHERE id = 'quote_victim';
ROLLBACK;
INSERT INTO fixture_assertions(name, ok) VALUES ('quote_rollback', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'quote_noop') FROM resource_revisions WHERE kind = 'quote' AND resource_id = 'quote_victim'));

SELECT name, ok FROM fixture_assertions ORDER BY name;
-- Expected: all rows ok=1. Any failure stops db.exec with a CHECK/NOT NULL error.
