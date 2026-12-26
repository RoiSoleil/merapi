@Deprecated(forRemoval = true)
interface R {
}
record D(int a) implements R {
}
class E {
  record C(int a) implements R {
  }
  enum F implements R {
  }
  @SuppressWarnings("removal")
  record G() implements R {
  }
}
enum K implements R {
}
