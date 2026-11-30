interface CostModel {
    double fee();

    boolean equals(CostModel other);
}

record Fixed(double fee) implements CostModel {
    @Override
    public boolean equals(CostModel other) {
        return other != null && other.fee() == fee;
    }
}

public class Main {
    public static void main(String[] args) {
        Fixed a = new Fixed(1.0);
        Fixed b = new Fixed(1.0);
        System.out.println(a.equals(b) + " " + a.equals((Object) b) + " " + (a.hashCode() == b.hashCode()) + " " + a);
    }
}
