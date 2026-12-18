-- CREATE OR REPLACE PACKAGE commented_pkg AS
CREATE SEQUENCE payroll_seq START WITH 1;
CREATE SYNONYM payroll_syn FOR hr.payroll;
CREATE OR REPLACE PUBLIC SYNONYM payroll_pub FOR hr.payroll;
CREATE MATERIALIZED VIEW payroll_mv AS SELECT 1 FROM dual;

CREATE OR REPLACE PACKAGE payroll_pkg AS
  PROCEDURE close_run (p_run IN NUMBER);
END payroll_pkg;
/

CREATE OR REPLACE PACKAGE BODY payroll_pkg AS
  PROCEDURE close_run (p_run IN NUMBER) IS
    v_total payroll.amount%TYPE;
  BEGIN
    SELECT SUM(amount) INTO v_total FROM payroll WHERE run_id = p_run;
  END close_run;
END payroll_pkg;
/

CREATE OR REPLACE PROCEDURE audit_run (p_run NUMBER) AS
BEGIN
  NULL;
END;
/

CREATE OR REPLACE FUNCTION net_pay (p_gross NUMBER) RETURN NUMBER IS
BEGIN
  RETURN p_gross * 0.8;
END;
/

CREATE OR REPLACE TRIGGER payroll_bi BEFORE INSERT ON payroll FOR EACH ROW
BEGIN
  :NEW.created := SYSDATE;
END;
/
