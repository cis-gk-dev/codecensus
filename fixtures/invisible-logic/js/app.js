// eval("commented") and "SELECT * FROM commented_table" are comments.
function run(secretCode, secretTable) {
  eval(secretCode);
  const f = new Function('secretArg', 'return secretArg');
  setTimeout('secretTimer()', 10);
  setTimeout(function () {}, 10);
  with (secretTable) { secretField; }
  const q = `SELECT secret_col FROM ${secretTable}`;
  const label = 'Update available';
  return f;
}
