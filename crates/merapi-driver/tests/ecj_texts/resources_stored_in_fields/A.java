import java.io.*;
class A {
  InputStream c; static InputStream s; A n; static A t;
  A get() { return this; }
  void m1(A b) throws IOException { InputStream q = new FileInputStream("a"); b.c = q; }
  void m2(A b) throws IOException { InputStream q = new FileInputStream("a"); this.c = q; }
  void m3(A b) throws IOException { InputStream q = new FileInputStream("a"); n.c = q; }
  void m4(A b) throws IOException { InputStream q = new FileInputStream("a"); this.n.c = q; }
  void m5(A b) throws IOException { InputStream q = new FileInputStream("a"); get().c = q; }
  void m6(A b) throws IOException { InputStream q = new FileInputStream("a"); A.s = q; }
  void m7(A b) throws IOException { InputStream q = new FileInputStream("a"); A.t.c = q; }
  void m8(InputStream[] b) throws IOException { InputStream q = new FileInputStream("a"); b[0] = q; }
  void m9(A b) throws IOException { InputStream q = new FileInputStream("a"); b.n.c = q; }
  void m10(A b) throws IOException { InputStream q = new FileInputStream("a"); (b).c = q; }
  void m11(A b) throws IOException { InputStream q = new FileInputStream("a"); b.s = q; }
  void m12(A b) throws IOException { InputStream q = new FileInputStream("a"); c = q; }
}
