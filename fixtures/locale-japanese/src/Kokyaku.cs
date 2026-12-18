namespace Kokyaku
{
    // 顧客を表すクラス。名前と年齢を持ちます。
    public class 顧客
    {
        public string 名前 { get; set; }
        public int nenrei { get; set; }
        public string Name { get; set; }

        // Returns the customer label
        public string Label() { return Name; }

        // café résumé: a non-ASCII comment that is not Japanese
        public string Raw = "日本語の文字列 // not a comment";
    }
}
