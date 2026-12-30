import java.util.*;
class A extends B {
  void foo(List<A> l) {}
  void bar(short s, int i) {}
  void t() { this.foo((List) null); bar((short) 1, (short) 2); }
}
class B {
  void foo(List<Object> l) {}
  void bar(int i, short s) {}
}
