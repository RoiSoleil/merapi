import p.Outer; import p.Outer.*;
class Main<K> extends Gen<String> { Main(Outer<String> m) { m.super(); } }
class Ko1 { Gen<String> a; }
class Ko3 extends Outer { Gen<String> g; class S { Gen<String> h; } }
class Ko4 { SubK.Gen<String> a; Outer.Gen<String> c; Object o = (Gen<String>) null; }
class SubK<X> extends Outer<X> { }
