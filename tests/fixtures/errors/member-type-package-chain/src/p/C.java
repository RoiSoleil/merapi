package p;

public class C {
    static class T {
        String id() {
            return "C.T";
        }
    }

    String fromC() {
        return new T().id();
    }
}
