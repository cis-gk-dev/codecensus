-- CREATE TABLE commented_out_table (id int);
/* CREATE PROCEDURE dbo.commented_out_proc AS SELECT 1
   CREATE TRIGGER trg_commented ON dbo.x AFTER INSERT AS SELECT 1 */
CREATE TABLE dbo.PayrollRun (RunId int NOT NULL, Note varchar(50) DEFAULT 'CREATE VIEW fake');
GO
CREATE UNIQUE CLUSTERED INDEX IX_PayrollRun ON dbo.PayrollRun (RunId);
GO
CREATE VIEW dbo.vw_PayrollRun AS SELECT RunId FROM dbo.PayrollRun;
GO
CREATE PROCEDURE dbo.usp_ClosePayrollRun @RunId int
AS
BEGIN
    SET NOCOUNT ON;
    UPDATE dbo.PayrollRun SET Note = 'CREATE SEQUENCE not_real' WHERE RunId = @RunId;
END
GO
CREATE OR ALTER FUNCTION dbo.fn_NetPay (@gross money) RETURNS money
AS
BEGIN
    RETURN @gross * 0.8;
END
GO
CREATE TRIGGER dbo.trg_PayrollAudit ON dbo.PayrollRun AFTER INSERT, UPDATE
AS
BEGIN
    INSERT INTO dbo.PayrollAudit SELECT * FROM inserted;
END
GO
