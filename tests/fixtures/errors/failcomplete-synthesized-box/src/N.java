class N implements java.io.Serializable {
    Double d = 1.0;
    boolean b = d.isNaN();
    double v = d.doubleValue();
    int h = d.hashCode();
    Comparable<Double> c = d;
    java.io.Serializable s = new int[0];
    Object o = (java.io.Serializable) "x";
}
