<?php
// eval($commented) and "SELECT * FROM commented_table" are comments.
class SecretRepo
{
    public function run($secretHandler, $secretMethod, $secretClass, $name)
    {
        $secretHandler();
        $this->$secretMethod();
        self::$secretMethod();
        $obj = new $secretClass();
        $$name = 1;
        call_user_func('secret_callback', 1);
        call_user_func_array([$obj, 'secretMethod'], []);
        $fn = create_function('$a', 'return $a;');
        eval('secret_eval();');
        $pdo = new PDO('mysql:host=secrethost');
        $pdo->query("SELECT secret_col FROM secret_table");
        $stmt = $pdo->prepare('UPDATE secret_table SET secret_col = ?');
        mysqli_query($link, 'SELECT 1 FROM dual');
        $label = 'Select an option';
        return new static();
    }
}
