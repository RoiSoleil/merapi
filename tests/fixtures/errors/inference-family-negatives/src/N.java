class N {
  static class Codec {}

  abstract static class Builder<T, C extends Codec, B extends Builder<T, C, B>> {}

  static class Out<C extends Codec, T extends Out<C, T, B>, B extends Builder<T, C, B>> {
    Out(C c) {}
  }

  void fbounded() {
    Object o = new Out<>("text");
    Out<Codec, ?, ?> p = new Out<>(new Object());
  }
}
