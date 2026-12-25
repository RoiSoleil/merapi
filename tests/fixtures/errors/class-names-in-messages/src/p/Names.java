package p;

class Names {
    static class Twice {}

    interface Twice {}

    class Inner {
        int field;
        int field;
    }

    abstract class Range {
        abstract void run();
    }

    class Prefix extends Range {}

    @interface Marker {
        String A = "a";
        String A = "b";
    }
}
