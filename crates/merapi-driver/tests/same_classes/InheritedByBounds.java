public class InheritedByBounds {
 static abstract class Job<J extends Job<J, R>, R> { public abstract boolean ok(); public abstract boolean ok3(); } interface Tk { void run(); default boolean ok3() { return true; } } interface Pj<J extends Job<J, R> & Pj<J, R>, R> extends Tk { default boolean ok() { return true; } }
 static abstract class Mix<J extends Job<J, R> & Pj<J, R> & Tk, R> { abstract J as(); boolean t() { return as().ok() && as().ok3(); } }
 interface Prov { } interface Http extends Prov { interface B<P extends Http, Q extends B<P, Q>> { P build(); } interface B2<P extends Http> { P build(); } } interface Sdk<B extends Sdk<B, T>, T> { T build(); } interface Cpy<B extends Cpy<B, T>, T extends Tcb<B, T>> extends Sdk<B, T> { B copy(); } interface Tcb<B extends Cpy<B, T>, T extends Tcb<B, T>> { B toB(); }
 interface HB<P extends Http, Q extends HB<P, Q>> extends Http.B<P, Q>, Sdk<Q, P> { }
 static class Cont implements Http, Tcb<CB, Cont> { public CB toB() { return null; } static CB builder() { return null; } } interface CB extends Http.B<Cont, CB>, Cpy<CB, Cont> { } interface CB2 extends Cpy<CB2, Con2>, Http.B2<Con2> { } static class Con2 implements Http, Tcb<CB2, Con2> { public CB2 toB() { return null; } }
 Http h; void a(CB2 c) { h = Cont.builder().build(); Prov p = Cont.builder().build(); Cont x = Cont.builder().build(); h = c.build(); }
 static class Nd { Nd par() { return null; } } interface NC<N, C extends NC<N, C>> { N cur(); } interface LC { Nd cur(); } interface Fc extends NC<Nd, Fc>, LC { } interface Fd extends LC, NC<Nd, Fd> { }
 void b(Fc f, Fd g) { Nd n = f.cur(); n = g.cur(); f.cur().par(); g.cur().par(); f.cur(); Object o = f.cur(); }
 public static void main(String[] a) { } }
