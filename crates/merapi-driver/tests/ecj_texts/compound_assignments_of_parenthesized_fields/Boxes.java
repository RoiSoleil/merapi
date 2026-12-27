class Named<T> { private int s; void m(Named<T> p) { p.s++; } }
class Around<T> { private String s = ""; void m(Around<T> p) { (p).s += "b"; } }
class Chained<T> { private int s; Chained<T> q; void m(Chained<T> p) { (p.q).s++; (p).q.s++; } }
class Shared<T> { private static int s; void m(Shared<T> p) { (p).s++; } }
class Plain { private int s; Plain q; void m(Plain p) { (p).s++; (p.q).s += 1; } }
