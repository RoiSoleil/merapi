import java.util.function.*;
class Rh {
  int m() {
    StringBuilder used = new StringBuilder("abc");
    IntSupplier length = used::length;
    StringBuilder unused = new StringBuilder("abc");
    return length.getAsInt();
  }
}
class Outer<T> {
  class Inner {
    Inner same() { return new Inner(); }
  }
}
