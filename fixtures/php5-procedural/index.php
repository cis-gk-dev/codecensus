<?
include 'lib/db.php';
include $_GET['page'] . '.php';

global $link;
$link = mysql_connect('localhost', 'root', '');
mysql_select_db('shop', $link);
$rows = mysql_query("SELECT * FROM orders WHERE id = " . $_REQUEST['id']);
while ($row = mysql_fetch_assoc($rows)) {
    echo $row['name'];
}
?>
