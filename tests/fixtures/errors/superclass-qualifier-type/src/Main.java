class Main<T> { class Inner { } static class S extends Inner { S(Main<String> f) { f.super(); } } }
class B8<K> { class In{} class S2 extends In{ S2(B8<String> t){t.super();} } }
class C2 { class In{} static class S extends In{ S(){ "x".super(); } } }
class Xgi073<K> { class In {}
class S extends In{ S(Xgi073<? extends Number> q){ q.super(); } }
}
class Xgi183<K> { class In {}
class S extends Xgi183<? extends Number>.In{ S(Xgi183<?> q){ q.super(); } }
}
class Xgi248<K> { class In {}
class S extends Xgi248<String>.In{ S(Xgi248<? extends Number> q){ q.super(); } }
}
