class G0<X> {
static int q;
void a() {
q = G0.q;
G0.q = q;
G0.q = G0.q;
q = q;
}
static void b() {
q = G0.q;
}
class I0 {
static int k;
void a() {
k = I0.k;
I0.k = k;
q = G0.q;
q = q;
}
}
static class S {
static int k;
void a() {
k = S.k;
k = G0.S.k;
q = G0.q;
}
}
static class T<Y> {
static int k;
void a() {
k = T.k;
k = k;
}
}
}
class A1<X> {
static int q;
}
class B1 extends A1<String> {
void a() {
q = B1.q;
q = A1.q;
q = q;
B1.q = A1.q;
}
}
class C1 extends A1 {
void a() {
q = C1.q;
q = A1.q;
}
}
class D1<Y> extends A1<Y> {
void a() {
q = D1.q;
q = A1.q;
D1.q = A1.q;
}
}
