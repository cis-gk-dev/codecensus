package kokyaku;

// 顧客情報を管理するクラスです。
// このクラスは注文処理から呼び出されます。
public class KokyakuService {
    // 顧客の数を数えます
    private int kokyakuSu = 0;
    private int count = 0;

    /* 注文を登録して、在庫を更新します。
       エラーのときは例外を投げます。 */
    public void tourokuChumon(int chumonBango) {
        kokyakuSu = kokyakuSu + 1; // 件数を増やす
        count++;
    }

    // plain english comment
    public int getCount() {
        return count;
    }
}
