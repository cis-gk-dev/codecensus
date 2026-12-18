CREATE TABLE `payroll_run` (`run_id` int NOT NULL, `note` varchar(50));
CREATE VIEW `payroll_v` AS SELECT `run_id` FROM `payroll_run`;

DELIMITER //
CREATE DEFINER=`root`@`localhost` PROCEDURE `close_run`(IN p_run INT)
BEGIN
  UPDATE `payroll_run` SET `note` = 'closed' WHERE `run_id` = p_run;
END//

CREATE FUNCTION `net_pay`(gross DECIMAL(10,2)) RETURNS DECIMAL(10,2) DETERMINISTIC
BEGIN
  RETURN gross * 0.8;
END//

CREATE TRIGGER `payroll_bi` BEFORE INSERT ON `payroll_run` FOR EACH ROW
BEGIN
  SET NEW.`note` = 'new';
END//
DELIMITER ;
