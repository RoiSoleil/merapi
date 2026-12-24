@A2.Q class A5 { }
@A6.B.C class A6 { private static class B { @interface C {} } }
@AN.A(AN.K) class AN { private static final int K = 1; private @interface A { int value(); } @A(K) int f; @AN.A(AN.K) void m() {} @AN.A(AN.K) class In {} @interface P { int value(); } }
@A2.P(A2.K) class A2 { static final int K = 1; @interface P { int value(); } private @interface Q {} }
class A3<@AN.P(A3.K) T> { private static final int K = 1; }
@AN.P(A7.B.K) class A7 { private static class B { static final int K = 1; } }
@AN.P(A8.B.K) class A8 { static class B { private static final int K = 1; } }
@AN.P(A9.B.K + 1) interface A9 { class B { static final int K = 1; } }
@interface P { int value(); }
@P(B1.C.K) class B1 { private static class C { static final int K = 1; } }
@P(B2.K) class B2 { protected static final int K = 1; static class In { } }
@P(B3.f()) class B3 { private static int f() { return 1; } }
@P(1 + B5.K) enum B5 { X; private static final int K = 1; }
@P(B6.K) record B6(int a) { private static final int K = 1; }
@P(B7.K) interface B7 { int K = 1; }
class B8 { @P(B8.K) class In { } private static final int K = 1; @P(K) int f; void m() { @P(K) int l; @P(B8.K) class L { } } }
@Q(B9.class) class B9 { private static class In { } } @interface Q { Class<?> value(); }
@Q(C1.In.class) class C1 { private static class In { } }
@Q(C2.In[].class) class C2<T> { private static class In { } }
class C3<@P(C3.K) T> { private static final int K = 1; <@P(C3.K) U> void m() { } }
