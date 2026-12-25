package p; class P { sealed class A permits q.B, p.C, P.D {} non-sealed class D {} } class C {} sealed interface I permits p.C, q.B {}
