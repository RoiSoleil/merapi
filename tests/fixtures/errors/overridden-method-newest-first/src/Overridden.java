class Base<T> {
    public Integer b(T x) {
        return 1;
    }

    public Number b(String x) {
        return 2;
    }
}

class Derived extends Base<String> {
    public Object b(String x) {
        return null;
    }
}
