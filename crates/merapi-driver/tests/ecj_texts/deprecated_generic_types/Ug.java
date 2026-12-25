class Ug {
  Gen<String>[] parameterized; Gen raw; Object diamond = new Gen<>(); Gen.Raw<String> qualifier;
  Out<String>.In<String> inner; Out.Nested<String> nested; Object constructor = new Out<>(1);
  Object captured(Out<?> o, Cap<? extends Number> c) { return c.field; } int called(Cap<?> c) { return c.method(); }
  @Deprecated void hidden(Gen<Integer> g, Gen r) { }
  @SuppressWarnings("deprecation") void useful(Object o) { if (o instanceof Gen<?>) { } }
  @SuppressWarnings("removal") void useless(Gen<Long> g) { }
}
class Header extends Gen<Byte> { Gen<Byte> same; Gen<Short> other; void m() { class Local extends Gen<Character> { } } }
class Commented extends Doc<Byte> { Doc<Byte> same; }
