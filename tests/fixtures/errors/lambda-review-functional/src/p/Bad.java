package p;
@FunctionalInterface
interface Bad { void a(); void b(); }
@FunctionalInterface
interface None { }
@FunctionalInterface
class C { }
class Use {
  void m() {
    Bad b = () -> {};
    None n = () -> {};
    java.util.List<String> l = () -> {};
  }
}
