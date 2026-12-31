class Y implements AutoCloseable { public void close() {} }
class A {
    void good() { Y y = new Y(); try (y; y) {} }
    void same() { Y y = new Y(); try (y; y) {} int x; x = "s"; }
    void bad() { int x; x = "s"; }
}
class L {
    void good() { Y y = new Y(); try (y; y) {} }
    void lambda() { Runnable r = () -> { int x; x = "s"; }; }
}
