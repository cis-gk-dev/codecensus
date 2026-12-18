<?php
require_once 'includes/db.php';

function order_rows_html($orders) {
    foreach ($orders as $order) {
?>
    <tr class="<?php echo $order['status'] == 'open' ? 'open' : 'closed'; ?>">
        <td><?php echo htmlspecialchars($order['name']); ?></td>
    </tr>
<?php
    }
}

$link = db_connect('localhost', 'root', '');
$orders = db_fetch_all("SELECT * FROM orders");
if (count($orders) == 0):
?>
<p>No orders.</p>
<?php else: ?>
<table>
<?php order_rows_html($orders); ?>
</table>
<?php endif; ?>
