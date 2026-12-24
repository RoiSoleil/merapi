class Main<Q> { class I { class J {} } static class S { S(int i) {} S() {} class K {} } static class G<A> {} interface F {} static abstract class A {} enum E { X } record R(int i) {} static final class Z {} class IG<B> {} private static class PS { private PS() {} }
 Main<String> e; S s; static int bad() { return y; }
 void m() { Object o;
  o = e.new S() {};
  o = e.new S();
  o = e.new S(1) { int q = zz; };
  o = e.new S("");
  o = e.new S(zz);
  o = e.new G<String>() {};
  o = e.new G<>() {};
  o = e.new G<>();
  o = e.new G<String>();
  o = e.new F() {};
  o = e.new F();
  o = e.new F(1) {};
  o = e.new A() {};
  o = e.new A();
  o = e.new E() {};
  o = e.new E();
  o = e.new R(1) {};
  o = e.new R(1);
  o = e.new Z() {};
  o = e.new Z();
  o = e.new I() {};
  o = e.new I().new J() {};
  o = e.new I().new J();
  o = e.new J() {};
  o = e.new J();
  o = e.new PS() {};
  o = e.new PS();
  o = s.new K() {};
  o = s.new S() {};
  o = s.new K();
  o = this.new S() {};
  o = this.new S();
  o = (e).new S() {};
  o = e.new IG<String>() {};
  o = e.new IG<>() {};
  o = e.new IG();
  o = e.new String() {};
  o = e.new String();
  o = "".new S() {};
  o = e.new <String>S() {};
  o = e.new S() {}.toString();
  o = e.new @Deprecated S() {};
  o = e.new S().new K();
  o = new I().new J() {};
 }
 static void st() { Object o = new I() {}; o = new I(); }
}
