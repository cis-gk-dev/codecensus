CREATE TABLE payroll_run (run_id serial PRIMARY KEY, note text DEFAULT 'CREATE TABLE inside_string');
CREATE INDEX payroll_run_note ON payroll_run (note);
CREATE SEQUENCE payroll_run_seq;

CREATE OR REPLACE FUNCTION payroll_touch() RETURNS trigger AS $$
BEGIN
  -- CREATE TABLE inside_body (x int);
  NEW.note := 'touched';
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE FUNCTION payroll_total(run int) RETURNS numeric AS $tag$
  SELECT sum(amount) FROM payroll WHERE run_id = run
$tag$ LANGUAGE sql;

CREATE TRIGGER payroll_touch_t BEFORE UPDATE ON payroll_run
  FOR EACH ROW EXECUTE FUNCTION payroll_touch();
