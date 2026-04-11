export type CurrencyInfo = {
  code: string;
  label: string;
  symbol: string;
};

export const currencies: CurrencyInfo[] = [
  { code: "JPY", label: "日本円", symbol: "¥" },
  { code: "USD", label: "米ドル", symbol: "$" },
  { code: "EUR", label: "ユーロ", symbol: "€" },
  { code: "GBP", label: "英ポンド", symbol: "£" },
  { code: "KRW", label: "韓国ウォン", symbol: "₩" },
  { code: "CNY", label: "人民元", symbol: "¥" },
  { code: "TWD", label: "台湾ドル", symbol: "NT$" },
  { code: "HKD", label: "香港ドル", symbol: "HK$" },
  { code: "SGD", label: "シンガポールドル", symbol: "S$" },
  { code: "AUD", label: "豪ドル", symbol: "A$" },
  { code: "CAD", label: "カナダドル", symbol: "C$" },
  { code: "CHF", label: "スイスフラン", symbol: "CHF" },
  { code: "THB", label: "タイバーツ", symbol: "฿" },
  { code: "INR", label: "インドルピー", symbol: "₹" },
  { code: "NZD", label: "NZドル", symbol: "NZ$" },
  { code: "SEK", label: "スウェーデンクローナ", symbol: "kr" },
  { code: "NOK", label: "ノルウェークローネ", symbol: "kr" },
  { code: "DKK", label: "デンマーククローネ", symbol: "kr" },
  { code: "MXN", label: "メキシコペソ", symbol: "$" },
  { code: "BRL", label: "ブラジルレアル", symbol: "R$" },
  { code: "PHP", label: "フィリピンペソ", symbol: "₱" },
  { code: "IDR", label: "インドネシアルピア", symbol: "Rp" },
  { code: "MYR", label: "マレーシアリンギット", symbol: "RM" },
  { code: "VND", label: "ベトナムドン", symbol: "₫" },
];

const currencyMap = new Map(currencies.map((c) => [c.code, c]));

export function getCurrencyInfo(code: string): CurrencyInfo | undefined {
  return currencyMap.get(code);
}
