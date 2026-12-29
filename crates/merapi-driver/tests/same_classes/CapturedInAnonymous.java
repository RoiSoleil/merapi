import java.io.*; import java.util.function.*;
class CapturedInAnonymous { interface S extends Supplier<Object>, Serializable { }
 <Y extends Exception> void a(Y y) { new Object() { Object o; { o = (S) () -> "a" + y; } }; }
 <Y extends Exception> void b(Y y) { new Object() { Object o = (S) () -> "a" + y; }; }
 <Y extends Exception> void c() { new Object() { Object o = (S) () -> "a"; }; }
 <Y extends Exception> void d() { new Object() { Object o; { o = (S) () -> "a"; } }; }
 void e() { new Object() { Object o; { o = (S) () -> "a"; } }; }
 void f(String y) { new Object() { Object o; { o = (S) () -> "a" + y; } }; } }
