class Ju {
  @SuppressWarnings("unused") /** @deprecated */ void after(Old o) { }
  @SuppressWarnings("unused") public /** @deprecated */ void between(Old o) { }
  public /** @deprecated */ void modifier(Old o) { }
  /** @deprecated */ @SuppressWarnings("unused") /** other */ void replaced(Old o) { }
  /** @deprecated */ Old commented = new Old();
  @Deprecated Old annotated = new Old();
  void calls(Lib l) { l.annotated(); Lib.between(); }
  enum E { @Deprecated A { Old o; }, B { Old o; } }
  record R(Old o) { }
}
