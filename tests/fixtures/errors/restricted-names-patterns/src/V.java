class V {
    record R(Object o) {}
    void m(Object o) {
        if (o instanceof R(var x)) {}
        if (o instanceof var y) {}
        if (o instanceof record z) {}
        java.util.function.IntUnaryOperator f = (var q) -> 1;
        switch (o) { case R(var w) -> {} default -> {} }
    }
}
