@Deprecated class Old { }
class Lib {
  @SuppressWarnings("unused") /** @deprecated */ void annotated() { new Old(); }
  @SuppressWarnings("unused") public /** @deprecated */ static void between() { new Old(); }
}
