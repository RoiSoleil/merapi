class RepeatedInterface { static class B { } interface Bz { B cur(); } interface Pq<T> { T cur(); } interface Mm extends Bz { B cur(); }
 static abstract class Kc implements Bz, Pq<B>, Mm { } static abstract class Ab extends Kc implements Pq<B> { }
 static Object c(Ab x) { return x.cur(); } static Object d(Kc x) { return x.cur(); } }
