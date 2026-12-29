public class MergedAbstracts { static class Nd { }
 interface NC<N> { N cur(); } interface LC { Nd cur(); } interface F1 extends NC<Nd>, LC { } interface F2 extends LC, NC<Nd> { }
 interface A<N> { N cur(); } interface Z { Nd cur(); } interface G1 extends A<Nd>, Z { } interface G2 extends Z, A<Nd> { }
 interface T0 { } interface R extends T0 { Nd cur(); } interface H1 extends A<Nd>, R { } interface H2 extends R, A<Nd> { } interface A3<N> extends T0 { N cur(); } interface K1 extends A3<Nd>, Z { } interface K2 extends Z, A3<Nd> { }
 interface S1 extends F1 { } interface S2 extends LC, F1 { } interface S3 extends NC<Nd>, F2 { } static abstract class C1 implements NC<Nd>, LC { } static abstract class C2 implements LC, NC<Nd> { } static abstract class C3 extends C1 implements Z { }
 void f1(F1 x) { x.cur(); } void f2(F2 x) { x.cur(); } void g1(G1 x) { x.cur(); } void g2(G2 x) { x.cur(); } void h1(H1 x) { x.cur(); } void h2(H2 x) { x.cur(); } void k1(K1 x) { x.cur(); } void k2(K2 x) { x.cur(); }
 void s1(S1 x) { x.cur(); } void s2(S2 x) { x.cur(); } void s3(S3 x) { x.cur(); } void c1(C1 x) { x.cur(); } void c2(C2 x) { x.cur(); } void c3(C3 x) { x.cur(); }
 <T extends NC<Nd> & LC> void t1(T x) { x.cur(); } <T extends LC & NC<Nd>> void t2(T x) { x.cur(); } }
