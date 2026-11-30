-- shop_revision_v2: a synthetic shop schema modelled on the shape of a
-- real-world app's revision DDL; the names and data are made up, in-memory
-- only. Engine API callers must set Database.setTriggers(true) before writes.
-- sqlite3 callers may run this whole script; failed assertions violate CHECK.
-- Re-record: `lsc run lib/sqlite/harness/trigrec -- script
-- lib/sqlite/tests/testdata/trigger-shop-v2.sql
-- lib/sqlite/tests/trigger_test/recorded_shop_v2.lsc shopV2Want`.

CREATE TABLE orders(
          id TEXT PRIMARY KEY, number INTEGER NOT NULL, product_id TEXT NOT NULL, member_id TEXT NOT NULL,
          group_id TEXT, billing_rule TEXT NOT NULL, context TEXT NOT NULL DEFAULT 'store', store_id TEXT,
          visit_id TEXT, parent_order_id TEXT, kind TEXT NOT NULL DEFAULT 'order', estimate_id TEXT,
          inputs_json TEXT NOT NULL DEFAULT '{}', open_note_text TEXT NOT NULL DEFAULT '',
          intake_notes TEXT NOT NULL DEFAULT '', price_json TEXT NOT NULL, splits_json TEXT NOT NULL DEFAULT '[]',
          approved_price_limit INTEGER, slot_json TEXT, edit_rules_json TEXT NOT NULL,
          progress_steps_json TEXT NOT NULL, state TEXT NOT NULL, substate TEXT, payment_state TEXT NOT NULL DEFAULT 'none',
          pickup TEXT, assignee_user_id TEXT, assignee_kind TEXT, assigned_at TEXT, ready_at TEXT,
          location_json TEXT, images_json TEXT NOT NULL DEFAULT '[]', clerk_observations TEXT NOT NULL DEFAULT '',
          minutes_intake INTEGER NOT NULL DEFAULT 0, minutes_work INTEGER NOT NULL DEFAULT 0,
          timer_json TEXT, tools_json TEXT, parts_json TEXT, rating INTEGER, rating_comment TEXT,
          bonus INTEGER NOT NULL DEFAULT 0, labels_json TEXT NOT NULL DEFAULT '[]', carrier_confirmation TEXT,
          return_location_json TEXT, shelf_id TEXT, insured_value INTEGER NOT NULL DEFAULT 0,
          storage_json TEXT, source TEXT NOT NULL DEFAULT 'app', idempotency_key TEXT,
          delay_hold_json TEXT, cancelled_json TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
          done_at TEXT, source_ref TEXT
        ) STRICT;
CREATE UNIQUE INDEX orders_number ON orders(number);

CREATE TABLE estimates(
          id TEXT PRIMARY KEY, product_id TEXT NOT NULL, member_id TEXT NOT NULL, group_id TEXT,
          billing_rule TEXT NOT NULL, context TEXT NOT NULL DEFAULT 'store', store_id TEXT, visit_id TEXT,
          inputs_json TEXT NOT NULL DEFAULT '{}', draft INTEGER NOT NULL DEFAULT 0, step INTEGER NOT NULL DEFAULT 0,
          price_json TEXT, splits_json TEXT NOT NULL DEFAULT '[]', slot_json TEXT, edit_rules_json TEXT,
          rush_required INTEGER NOT NULL DEFAULT 0, confirmed_at TEXT, coupon_code TEXT,
          price_version_id TEXT, source TEXT NOT NULL DEFAULT 'app', expires_at TEXT, accepted_order_id TEXT,
          created_at TEXT NOT NULL, updated_at TEXT NOT NULL
        ) STRICT;

-- Reduced legacy tables used by the separate confirmation SQL example.
CREATE TABLE users(id TEXT PRIMARY KEY, active INTEGER NOT NULL, admin INTEGER NOT NULL DEFAULT 0, member_id TEXT) STRICT;
CREATE TABLE roles(user_id TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY(user_id, role)) STRICT;
CREATE TABLE groups(id TEXT PRIMARY KEY) STRICT;
CREATE TABLE group_members(group_id TEXT NOT NULL, member_id TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY(group_id, member_id)) STRICT;
CREATE TABLE threads(id TEXT PRIMARY KEY, member_id TEXT NOT NULL, order_id TEXT, claimed_by TEXT) STRICT;
CREATE TABLE audit(id TEXT PRIMARY KEY, seq INTEGER NOT NULL UNIQUE, at TEXT NOT NULL, principal TEXT NOT NULL, scope TEXT NOT NULL, active_role TEXT NOT NULL, action TEXT NOT NULL, target TEXT NOT NULL, idempotency_key TEXT, before_json TEXT, after_json TEXT) STRICT;
CREATE TABLE order_events(id TEXT PRIMARY KEY, order_id TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL, from_state TEXT, to_state TEXT, substate TEXT, phase TEXT, note TEXT NOT NULL DEFAULT '', images_json TEXT NOT NULL DEFAULT '[]', principal TEXT NOT NULL, active_role TEXT NOT NULL, at TEXT NOT NULL, UNIQUE(order_id, seq)) STRICT;
CREATE TABLE events(id TEXT PRIMARY KEY, seq INTEGER NOT NULL UNIQUE, at TEXT NOT NULL, kind TEXT NOT NULL, order_id TEXT, thread_id TEXT, member_id TEXT, destination_id TEXT, product_id TEXT, channel TEXT, payload_json TEXT NOT NULL DEFAULT '{}') STRICT;
CREATE TABLE fixture_assertions(name TEXT PRIMARY KEY, ok INTEGER NOT NULL CHECK(ok = 1)) STRICT;
CREATE TABLE fixture_saved(name TEXT PRIMARY KEY, revision INTEGER NOT NULL) STRICT;

INSERT INTO orders(id, number, product_id, member_id, billing_rule, price_json, edit_rules_json, progress_steps_json, state, created_at, updated_at) VALUES ('order_live', 90001, 'prod_fixture', 'mem_fixture', 'self_pay', '{}', '{}', '[]', 'placed', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO estimates(id, product_id, member_id, billing_rule, draft, created_at, updated_at) VALUES ('estimate_live', 'prod_fixture', 'mem_fixture', 'self_pay', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');

BEGIN IMMEDIATE;
CREATE TABLE resource_revisions(
  kind TEXT NOT NULL CHECK(kind IN ('order', 'estimate')),
  resource_id TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  deleted INTEGER NOT NULL DEFAULT 0 CHECK(deleted IN (0, 1)),
  PRIMARY KEY(kind, resource_id)
) STRICT;
INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
SELECT 'order', id, 0, 0 FROM orders;
INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
SELECT 'estimate', id, 0, 0 FROM estimates;

CREATE TRIGGER context_orders_insert AFTER INSERT ON orders
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'order' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('order', NEW.id, 0, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_orders_update AFTER UPDATE ON orders
WHEN OLD.id IS NOT NEW.id
  OR OLD.number IS NOT NEW.number
  OR OLD.product_id IS NOT NEW.product_id
  OR OLD.member_id IS NOT NEW.member_id
  OR OLD.group_id IS NOT NEW.group_id
  OR OLD.billing_rule IS NOT NEW.billing_rule
  OR OLD.context IS NOT NEW.context
  OR OLD.store_id IS NOT NEW.store_id
  OR OLD.visit_id IS NOT NEW.visit_id
  OR OLD.parent_order_id IS NOT NEW.parent_order_id
  OR OLD.kind IS NOT NEW.kind
  OR OLD.estimate_id IS NOT NEW.estimate_id
  OR OLD.inputs_json IS NOT NEW.inputs_json
  OR OLD.open_note_text IS NOT NEW.open_note_text
  OR OLD.intake_notes IS NOT NEW.intake_notes
  OR OLD.price_json IS NOT NEW.price_json
  OR OLD.splits_json IS NOT NEW.splits_json
  OR OLD.approved_price_limit IS NOT NEW.approved_price_limit
  OR OLD.slot_json IS NOT NEW.slot_json
  OR OLD.edit_rules_json IS NOT NEW.edit_rules_json
  OR OLD.progress_steps_json IS NOT NEW.progress_steps_json
  OR OLD.state IS NOT NEW.state
  OR OLD.substate IS NOT NEW.substate
  OR OLD.payment_state IS NOT NEW.payment_state
  OR OLD.pickup IS NOT NEW.pickup
  OR OLD.assignee_user_id IS NOT NEW.assignee_user_id
  OR OLD.assignee_kind IS NOT NEW.assignee_kind
  OR OLD.assigned_at IS NOT NEW.assigned_at
  OR OLD.ready_at IS NOT NEW.ready_at
  OR OLD.location_json IS NOT NEW.location_json
  OR OLD.images_json IS NOT NEW.images_json
  OR OLD.clerk_observations IS NOT NEW.clerk_observations
  OR OLD.minutes_intake IS NOT NEW.minutes_intake
  OR OLD.minutes_work IS NOT NEW.minutes_work
  OR OLD.timer_json IS NOT NEW.timer_json
  OR OLD.tools_json IS NOT NEW.tools_json
  OR OLD.parts_json IS NOT NEW.parts_json
  OR OLD.rating IS NOT NEW.rating
  OR OLD.rating_comment IS NOT NEW.rating_comment
  OR OLD.bonus IS NOT NEW.bonus
  OR OLD.labels_json IS NOT NEW.labels_json
  OR OLD.carrier_confirmation IS NOT NEW.carrier_confirmation
  OR OLD.return_location_json IS NOT NEW.return_location_json
  OR OLD.shelf_id IS NOT NEW.shelf_id
  OR OLD.insured_value IS NOT NEW.insured_value
  OR OLD.storage_json IS NOT NEW.storage_json
  OR OLD.source IS NOT NEW.source
  OR OLD.idempotency_key IS NOT NEW.idempotency_key
  OR OLD.delay_hold_json IS NOT NEW.delay_hold_json
  OR OLD.cancelled_json IS NOT NEW.cancelled_json
  OR OLD.created_at IS NOT NEW.created_at
  OR OLD.updated_at IS NOT NEW.updated_at
  OR OLD.done_at IS NOT NEW.done_at
  OR OLD.source_ref IS NOT NEW.source_ref
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'order' AND resource_id = OLD.id AND OLD.id IS NOT NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    SELECT 'order', OLD.id, 1, 1 WHERE OLD.id IS NOT NEW.id
    ON CONFLICT(kind, resource_id) DO NOTHING;
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'order' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('order', NEW.id, 1, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_orders_delete AFTER DELETE ON orders
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'order' AND resource_id = OLD.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('order', OLD.id, 1, 1)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_estimates_insert AFTER INSERT ON estimates
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'estimate' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('estimate', NEW.id, 0, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_estimates_update AFTER UPDATE ON estimates
WHEN OLD.id IS NOT NEW.id
  OR OLD.product_id IS NOT NEW.product_id
  OR OLD.member_id IS NOT NEW.member_id
  OR OLD.group_id IS NOT NEW.group_id
  OR OLD.billing_rule IS NOT NEW.billing_rule
  OR OLD.context IS NOT NEW.context
  OR OLD.store_id IS NOT NEW.store_id
  OR OLD.visit_id IS NOT NEW.visit_id
  OR OLD.inputs_json IS NOT NEW.inputs_json
  OR OLD.draft IS NOT NEW.draft
  OR OLD.step IS NOT NEW.step
  OR OLD.price_json IS NOT NEW.price_json
  OR OLD.splits_json IS NOT NEW.splits_json
  OR OLD.slot_json IS NOT NEW.slot_json
  OR OLD.edit_rules_json IS NOT NEW.edit_rules_json
  OR OLD.rush_required IS NOT NEW.rush_required
  OR OLD.confirmed_at IS NOT NEW.confirmed_at
  OR OLD.coupon_code IS NOT NEW.coupon_code
  OR OLD.price_version_id IS NOT NEW.price_version_id
  OR OLD.source IS NOT NEW.source
  OR OLD.expires_at IS NOT NEW.expires_at
  OR OLD.accepted_order_id IS NOT NEW.accepted_order_id
  OR OLD.created_at IS NOT NEW.created_at
  OR OLD.updated_at IS NOT NEW.updated_at
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'estimate' AND resource_id = OLD.id AND OLD.id IS NOT NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    SELECT 'estimate', OLD.id, 1, 1 WHERE OLD.id IS NOT NEW.id
    ON CONFLICT(kind, resource_id) DO NOTHING;
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 0
    WHERE kind = 'estimate' AND resource_id = NEW.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('estimate', NEW.id, 1, 0)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TRIGGER context_estimates_delete AFTER DELETE ON estimates
BEGIN
  UPDATE resource_revisions
    SET revision = revision + 1, deleted = 1
    WHERE kind = 'estimate' AND resource_id = OLD.id;
  INSERT INTO resource_revisions(kind, resource_id, revision, deleted)
    VALUES ('estimate', OLD.id, 1, 1)
    ON CONFLICT(kind, resource_id) DO NOTHING;
END;

CREATE TABLE queued_tasks(
  id TEXT PRIMARY KEY,
  schema_version INTEGER NOT NULL DEFAULT 1 CHECK(schema_version > 0),
  principal TEXT NOT NULL,
  active_role TEXT NOT NULL CHECK(active_role IN ('member', 'clerk', 'staff')),
  member_id TEXT,
  thread_id TEXT,
  resource_kind TEXT NOT NULL CHECK(resource_kind IN ('order', 'estimate')),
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
CREATE INDEX queued_tasks_resource ON queued_tasks(resource_kind, resource_id, state);
CREATE INDEX queued_tasks_actor ON queued_tasks(principal, active_role, state);
COMMIT;

-- order conflict-action and tombstone regression.
INSERT INTO fixture_assertions(name, ok) VALUES ('order_backfill', (SELECT revision = 0 AND deleted = 0 FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
UPDATE orders SET source = 'first' WHERE id = 'order_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_live_replace', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live';
INSERT OR REPLACE INTO orders(id, number, product_id, member_id, billing_rule, price_json, edit_rules_json, progress_steps_json, state, created_at, updated_at) VALUES ('order_live', 90001, 'prod_fixture', 'mem_fixture', 'self_pay', '{}', '{}', '[]', 'placed', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('order_live_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_live_replace') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_delete', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live';
DELETE FROM orders WHERE id = 'order_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('order_delete', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_delete') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('order_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_dead_replace', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live';
INSERT OR REPLACE INTO orders(id, number, product_id, member_id, billing_rule, price_json, edit_rules_json, progress_steps_json, state, created_at, updated_at) VALUES ('order_live', 90001, 'prod_fixture', 'mem_fixture', 'self_pay', '{}', '{}', '[]', 'placed', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('order_dead_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_dead_replace') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('order_replaced_live', (SELECT deleted = 0 FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
DELETE FROM orders WHERE id = 'order_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_reinsert', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live';
INSERT INTO orders(id, number, product_id, member_id, billing_rule, price_json, edit_rules_json, progress_steps_json, state, created_at, updated_at) VALUES ('order_live', 90001, 'prod_fixture', 'mem_fixture', 'self_pay', '{}', '{}', '[]', 'placed', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('order_reinsert', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_reinsert') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT INTO orders(id, number, product_id, member_id, billing_rule, price_json, edit_rules_json, progress_steps_json, state, created_at, updated_at) VALUES ('order_dead', 90002, 'prod_fixture', 'mem_fixture', 'self_pay', '{}', '{}', '[]', 'placed', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE orders SET source = 'previous identity' WHERE id = 'order_dead';
DELETE FROM orders WHERE id = 'order_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_pk_old', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_pk_new', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_dead';
UPDATE orders SET id = 'order_dead' WHERE id = 'order_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('order_pk_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_pk_old') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('order_pk_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_pk_new') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('order_pk_old_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_live'));
INSERT INTO orders(id, number, product_id, member_id, billing_rule, price_json, edit_rules_json, progress_steps_json, state, created_at, updated_at) VALUES ('order_victim', 90003, 'prod_fixture', 'mem_fixture', 'self_pay', '{}', '{}', '[]', 'placed', '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE orders SET source = 'victim1' WHERE id = 'order_victim';
UPDATE orders SET source = 'victim2' WHERE id = 'order_victim';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_update_replace_old', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_update_replace_new', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim';
UPDATE OR REPLACE orders SET id = 'order_victim' WHERE id = 'order_dead';
INSERT INTO fixture_assertions(name, ok) VALUES ('order_update_replace_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_update_replace_old') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('order_update_replace_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_update_replace_new') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_ordinary_update_replace', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim';
UPDATE OR REPLACE orders SET source = 'changed again' WHERE id = 'order_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('order_ordinary_update_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'order_ordinary_update_replace') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'order_noop', revision FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim';
UPDATE OR REPLACE orders SET source = source, group_id = group_id WHERE id = 'order_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('order_noop', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'order_noop') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim'));
BEGIN IMMEDIATE;
UPDATE orders SET source = 'rolled back' WHERE id = 'order_victim';
ROLLBACK;
INSERT INTO fixture_assertions(name, ok) VALUES ('order_rollback', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'order_noop') FROM resource_revisions WHERE kind = 'order' AND resource_id = 'order_victim'));

-- estimate conflict-action and tombstone regression.
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_backfill', (SELECT revision = 0 AND deleted = 0 FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
UPDATE estimates SET source = 'first' WHERE id = 'estimate_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_live_replace', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live';
INSERT OR REPLACE INTO estimates(id, product_id, member_id, billing_rule, draft, created_at, updated_at) VALUES ('estimate_live', 'prod_fixture', 'mem_fixture', 'self_pay', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_live_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_live_replace') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_delete', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live';
DELETE FROM estimates WHERE id = 'estimate_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_delete', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_delete') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_dead_replace', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live';
INSERT OR REPLACE INTO estimates(id, product_id, member_id, billing_rule, draft, created_at, updated_at) VALUES ('estimate_live', 'prod_fixture', 'mem_fixture', 'self_pay', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_dead_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_dead_replace') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_replaced_live', (SELECT deleted = 0 FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
DELETE FROM estimates WHERE id = 'estimate_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_reinsert', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live';
INSERT INTO estimates(id, product_id, member_id, billing_rule, draft, created_at, updated_at) VALUES ('estimate_live', 'prod_fixture', 'mem_fixture', 'self_pay', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_reinsert', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_reinsert') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT INTO estimates(id, product_id, member_id, billing_rule, draft, created_at, updated_at) VALUES ('estimate_dead', 'prod_fixture', 'mem_fixture', 'self_pay', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE estimates SET source = 'previous identity' WHERE id = 'estimate_dead';
DELETE FROM estimates WHERE id = 'estimate_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_pk_old', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_pk_new', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_dead';
UPDATE estimates SET id = 'estimate_dead' WHERE id = 'estimate_live';
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_pk_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_pk_old') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_pk_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_pk_new') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_pk_old_tombstone', (SELECT deleted = 1 FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_live'));
INSERT INTO estimates(id, product_id, member_id, billing_rule, draft, created_at, updated_at) VALUES ('estimate_victim', 'prod_fixture', 'mem_fixture', 'self_pay', 0, '2026-11-27T20:00:00Z', '2026-11-27T20:00:00Z');
UPDATE estimates SET source = 'victim1' WHERE id = 'estimate_victim';
UPDATE estimates SET source = 'victim2' WHERE id = 'estimate_victim';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_update_replace_old', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_dead';
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_update_replace_new', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim';
UPDATE OR REPLACE estimates SET id = 'estimate_victim' WHERE id = 'estimate_dead';
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_update_replace_old', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_update_replace_old') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_dead'));
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_update_replace_new', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_update_replace_new') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_ordinary_update_replace', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim';
UPDATE OR REPLACE estimates SET source = 'changed again' WHERE id = 'estimate_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_ordinary_update_replace', (SELECT revision > (SELECT revision FROM fixture_saved WHERE name = 'estimate_ordinary_update_replace') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim'));
INSERT OR REPLACE INTO fixture_saved(name, revision) SELECT 'estimate_noop', revision FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim';
UPDATE OR REPLACE estimates SET source = source, group_id = group_id WHERE id = 'estimate_victim';
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_noop', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'estimate_noop') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim'));
BEGIN IMMEDIATE;
UPDATE estimates SET source = 'rolled back' WHERE id = 'estimate_victim';
ROLLBACK;
INSERT INTO fixture_assertions(name, ok) VALUES ('estimate_rollback', (SELECT revision = (SELECT revision FROM fixture_saved WHERE name = 'estimate_noop') FROM resource_revisions WHERE kind = 'estimate' AND resource_id = 'estimate_victim'));

SELECT name, ok FROM fixture_assertions ORDER BY name;
-- Expected: all rows ok=1. Any failure stops db.exec with a CHECK/NOT NULL error.
