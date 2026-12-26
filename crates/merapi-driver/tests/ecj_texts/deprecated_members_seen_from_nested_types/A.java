class G12<X> {
@Deprecated void w() {
}
class I12 {
void i() {
w();
G12.this.w();
}
class J12 {
void i() {
w();
}
}
}
Runnable r = () -> w();
Runnable s = this::w;
}

class G13<X> {
@Deprecated class I {
}
@Deprecated static class P {
}
@Deprecated record R() {
}
@Deprecated enum E {
A }
@Deprecated interface F {
}
I a;
P b;
R c;
E d;
F e;
G13.I f;
G13<String>.I g;
G13<X>.I h;
G13.P i;
I[] j;
java.util.List<I> k;
void m(Object o) {
new I();
boolean b = o instanceof I;
Object q = I.class;
}
class S13 extends I {
}
class T13 {
I a;
}
static class U {
G13.I z;
G13<String>.I y;
}
}
class G14<X> {
static class S<Y> {
@Deprecated class I {
}
@Deprecated class J<Z> {
}
@Deprecated static class K<Z> {
}
I a;
J<Y> b;
K<Y> c;
S<String>.I d;
}
S<X>.I e;
S.I f;
}
class G15 {
@Deprecated class I<Y> {
}
I<String> a;
I b;
G15.I<String> c;
class J<Z> {
@Deprecated class K {
}
K d;
J<String>.K e;
J.K f;
}
J<String>.K g;
}
interface G16<X> {
@Deprecated class C<Y> {
}
@Deprecated interface D<Y> {
}
C<String> a = null;
D<String> b = null;
class K {
@Deprecated class L {
}
L x;
}
}
class G17<X> {
void m() {
record R(int a) {
@Deprecated void w() {
}
@Deprecated static int q;
void i() {
w();
q = 1;
}
}
new R(1).w();
enum E {
A;
@Deprecated void w() {
}
void i() {
w();
}
}
E.A.w();
interface F {
@Deprecated void w();
default void i() {
w();
}
}
record S17<Y>() {
@Deprecated void w() {
}
void i() {
w();
}
}
new S17<String>().w();
}
}
class G18<X> {
@Deprecated void w() {
}
@Deprecated int f;
@Deprecated static void sm() {
}
@Deprecated static int q;
class I {
int a = f + q + G18.this.f;
void i() {
w();
sm();
G18.this.w();
f = 1;
}
class J18 {
void i() {
w();
sm();
int z = f + q;
}
}
}
static class S {
void i() {
sm();
q = 1;
}
}
static void t() {
sm();
q = 1;
class L {
void i() {
sm();
q = 1;
}
}
Runnable r = () -> {
sm();
q = 1;
};
}
void u() {
Runnable r = () -> {
sm();
q = 1;
w();
f = 1;
};
class L {
void i() {
sm();
q = 1;
w();
f = 1;
}
}
new Object() {
void z() {
w();
sm();
q = f;
}
};
}
}
class G19<X> {
class M {
@Deprecated void w() {
}
@Deprecated int f;
class I {
void i() {
w();
f = 1;
M.this.w();
}
}
}
class N19<Y> {
@Deprecated void w() {
}
@Deprecated int f;
class I {
void i() {
w();
f = 1;
N19.this.w();
}
}
}
static class S<Y> {
class I {
@Deprecated void w() {
}
class J19 {
void i() {
w();
}
}
}
}
}
class A20<X> {
@Deprecated void w() {
}
@Deprecated int f;
@Deprecated static void sm() {
}
@Deprecated static int q;
}
class B20 extends A20<String> {
class I {
void i() {
w();
f = 1;
sm();
q = 1;
}
}
void i() {
w();
f = 1;
sm();
q = 1;
Runnable r = () -> {
w();
sm();
f = q;
};
}
static class S {
void i() {
sm();
q = 1;
}
}
}
class C20<Y> extends A20<Y> {
class I {
void i() {
w();
f = 1;
sm();
q = 1;
}
}
}
class A21<X> {
@Deprecated void w() {
}
@Deprecated int f;
@Deprecated static void sm() {
}
@Deprecated static int q;
}
class B21 extends A21 {
class I {
void i() {
w();
f = 1;
sm();
q = 1;
}
}
void i() {
w();
f = 1;
sm();
q = 1;
}
}
class G22<X> {
class I {
@Deprecated class C {
}
C a;
static class Z {
@Deprecated class D {
}
D b;
@Deprecated void w() {
}
void i() {
w();
}
}
}
}
