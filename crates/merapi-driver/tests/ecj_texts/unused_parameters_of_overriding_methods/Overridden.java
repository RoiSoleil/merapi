interface Id { default void a(int p) { } void b(int p); static void s(int p) { } default void two(int p) { } }
interface Ie extends Id { default void b(int p) { } void a(int p); }
interface If { void two(int p); void u(int p); void w(int p); }
abstract class Ab { static void s(int x) { } abstract void c(int p); void d(int p) { } abstract void e(int p); public void two(int p) { } public void u(int p) { } private void v(int p) { } public static void t(int p) { } }
class Bb extends Ab { void c(int p) { } void e(int p) { } }
class Cc extends Bb { void c(int p) { } void d(int p) { } void e(int p) { } void v(int p) { } }
class X1 extends Ab { static void s(int x) { } void c(int p) { } void e(int p) { } public static void t(int p) { } }
class X2 implements Id { public void a(int p) { } public void b(int p) { } static void s(int p) { } }
class X3 implements Ie { public void a(int p) { } public void b(int p) { } }
class X4 extends X2 { public void a(int p) { } public void b(int p) { } }
class X5 extends X2 implements Id { public void a(int p) { } public void b(int p) { } }
abstract class X6 extends Ab implements If { public void two(int p) { } public void u(int p) { } }
abstract class X7 implements If, Id { public void two(int p) { } public void u(int p) { } }
abstract class X8 implements If { } abstract class X9 extends X8 { public void w(int p) { } }
interface Ig<T> { void g(T t); default void h(T t) { } } class Y1 implements Ig<String> { public void g(String t) { } public void h(String t) { } } class Y2 extends Y1 { public void g(String t) { } public void h(String t) { } }
abstract class Y3 extends Ab { abstract void c(int p); void d(int p) { } } class Y4 extends Y3 { void c(int p) { } void d(int p) { } void e(int p) { } }
class Y5 { public boolean equals(Object o) { return true; } } class Y6 extends Y5 { public boolean equals(Object o) { return true; } } enum Y7 implements If { A { public void two(int p) { } }; public void two(int p) { } public void u(int p) { } public void w(int p) { } }
class Y8 { { new X2() { public void a(int p) { } }; new Id() { public void a(int p) { } public void b(int p) { } }; } } interface Ih extends Id { default void a(int p) { } } interface Ii extends Id { void a(int p); } class Y9 implements Ih, Ii { public void a(int p) { } public void b(int p) { } }
abstract class Ta { abstract void z() throws java.io.IOException; void y() throws java.io.IOException { } static void x() throws java.io.IOException { } } interface Tb { default void w() throws java.io.IOException { } } class Tc extends Ta implements Tb { void z() throws java.io.IOException { } void y() throws java.io.IOException { } static void x() throws java.io.IOException { } public void w() throws java.io.IOException { } }
