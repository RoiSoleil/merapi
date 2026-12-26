class G0<X> {
static class S<Y> {
@Deprecated void w() {
}
void i() {
w();
this.w();
}
void j(S<String> s, S r, G0.S<Y> q) {
s.w();
r.w();
q.w();
}
@Deprecated S() {
}
S(int i) {
this();
}
static void k() {
new S<String>();
new S();
new G0.S<Integer>();
S<String> z = new S<>();
}
@Deprecated int f;
int g() {
return f + this.f;
}
int h(S<String> s, S r) {
return s.f + r.f;
}
@Deprecated static int q;
int l() {
return q + S.q + G0.S.q;
}
@Deprecated static void sm() {
}
void n() {
sm();
S.sm();
G0.S.sm();
Runnable r = this::w;
Runnable t = S::sm;
}
}
}
class G1<X> {
static class P {
@Deprecated void w() {
}
@Deprecated int f;
@Deprecated static int q;
@Deprecated P() {
}
void i(P p) {
w();
p.w();
f = p.f;
q = P.q + G1.P.q;
new P();
}
}
void o(P p) {
p.w();
p.f = 1;
new P();
P.q = 1;
}
}
class G2<X> {
class I {
@Deprecated void w() {
}
@Deprecated int f;
@Deprecated I() {
}
void i(I p, G2<String>.I s, G2.I r) {
w();
p.w();
s.w();
r.w();
f = p.f + s.f + r.f;
new I();
}
}
void o(I p) {
p.w();
p.f = 1;
new I();
}
static void t(G2<String> g) {
g.new I().w();
}
}
class G3<X> {
class I<Y> {
@Deprecated void w() {
}
@Deprecated int f;
void i(I<Y> p, G3<String>.I<String> s, I r) {
w();
p.w();
s.w();
r.w();
f = 1;
}
class K3 {
@Deprecated void z() {
}
void y() {
z();
w();
}
}
}
}
class G4 {
class I<Y> {
@Deprecated void w() {
}
void i(I<Y> p, I<String> s, I r) {
w();
p.w();
s.w();
r.w();
}
class K4 {
@Deprecated void z() {
}
void y() {
z();
w();
}
}
}
static class S<T> {
@Deprecated void w() {
}
void i(S r) {
w();
r.w();
}
class K4 {
@Deprecated void z() {
}
void y() {
z();
w();
}
}
}
}
class G5<X> {
static class S<Y> {
class I {
@Deprecated void w() {
}
@Deprecated int f;
void i() {
w();
f = 1;
}
class J5<Z> {
@Deprecated void z() {
}
void i() {
z();
w();
}
}
}
void u(I i, S<String>.I j) {
i.w();
j.w();
}
static class T<W> {
@Deprecated void w() {
}
void i() {
w();
}
}
}
class N5 {
@Deprecated void w() {
}
void i() {
w();
}
}
void a(S<X>.I i, S.T<X> t) {
i.w();
t.w();
}
}
class G6<X> {
record R<Y>(Y y) {
@Deprecated void w() {
}
@Deprecated static int q;
int i() {
w();
this.w();
return q + R.q;
}
@Deprecated R(int i, int j) {
this(null);
}
static Object n() {
return new R<String>(1, 2);
}
}
enum E {
A;
@Deprecated void w() {
}
@Deprecated int f;
void i() {
w();
A.w();
f = 1;
}
@Deprecated static void sm() {
}
void j() {
sm();
E.sm();
}
}
interface F6<Y> {
@Deprecated void w();
@Deprecated int K = 1;
default int i(F6<String> f) {
w();
f.w();
return K + F6.K;
}
}
void o(R<X> r, E e, F6<X> f) {
r.w();
e.w();
f.w();
e.f = 1;
}
}
interface G7<X> {
class S<Y> {
@Deprecated void w() {
}
void i() {
w();
}
class I7 {
@Deprecated void w() {
}
void i() {
w();
}
}
}
@Deprecated void t();
default void d() {
t();
this.t();
}
}
class G8<X> {
@Deprecated static void sm() {
}
@Deprecated static int q;
void a() {
sm();
G8.sm();
q = G8.q;
}
static void b() {
sm();
G8.sm();
q = 1;
new G8<String>().c();
}
@Deprecated void c() {
}
static class S {
void d(G8<String> g, G8 r) {
sm();
q = 1;
g.c();
r.c();
}
}
class I8 {
void e() {
sm();
c();
q = 1;
}
}
}
class G9<X> {
void m() {
class L {
@Deprecated void w() {
}
void i() {
w();
}
}
new L().w();
class LG<Y> {
@Deprecated void w() {
}
void i() {
w();
}
}
new LG<String>().w();
new Object() {
@Deprecated void w() {
}
void i() {
w();
}
};
}
static void s() {
class L {
@Deprecated void w() {
}
void i() {
w();
}
}
new L().w();
class LG<Y> {
@Deprecated void w() {
}
void i() {
w();
}
}
new LG<String>().w();
}
}
class G10 {
<T> void m() {
class L<Y> {
@Deprecated void w() {
}
void i() {
w();
}
}
new L<String>().w();
}
static class S<T> {
static <U> void s() {
class L {
@Deprecated void w() {
}
void i() {
w();
}
}
new L().w();
}
}
}
class G11<X> {
static class S<Y> {
@Deprecated void w() {
}
}
static class T extends S<String> {
void i() {
w();
this.w();
super.w();
}
}
class U11 extends S<X> {
void i() {
w();
super.w();
}
}
class V11 extends G11<X>.W11 {
void i() {
w();
}
}
class W11 {
@Deprecated void w() {
}
}
}
