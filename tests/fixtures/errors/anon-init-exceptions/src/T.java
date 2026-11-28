class T {
 void f() { new Object() { { if (true) throw new Exception(); } }; }
 void g() { Runnable r = () -> new Object() { Object o = Class.forName("x"); }; }
 void h() throws java.io.IOException { new Object() { { if (true) throw new Exception(); } }; }
}
