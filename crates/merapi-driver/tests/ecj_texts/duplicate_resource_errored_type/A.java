class Y implements AutoCloseable { public void close() {} }
class FieldError {
    int f = "s";
    void good() { Y y = new Y(); try (y; y) {} }
}
class InitError {
    { int x; x = "s"; }
    void good() { Y y = new Y(); try (y; y) {} }
}
class DuplicateField {
    int x;
    int x;
    void good() { Y y = new Y(); try (y; y) {} }
}
class HeaderError extends Missing {
    void good() { Y y = new Y(); try (y; y) {} }
}
class Sibling {
    void good() { Y y = new Y(); try (y; y) {} }
}
class Nested {
    static class Broken { int f = "s"; }
    void good() { Y y = new Y(); try (y; y) {} }
}
class OuterBroken {
    int f = "s";
    static class Inner { void good() { Y y = new Y(); try (y; y) {} } }
}
