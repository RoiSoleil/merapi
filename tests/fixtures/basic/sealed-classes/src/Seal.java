public class Seal {
    sealed interface Expr permits Num, Add, Neg { }
    record Num(int v) implements Expr { }
    record Add(Expr l, Expr r) implements Expr { }
    static final class Neg implements Expr {
        final Expr e;
        Neg(Expr e) { this.e = e; }
    }
    static abstract sealed class Animal { }
    static final class Dog extends Animal { }
    static non-sealed class Cat extends Animal { }
    static class Lion extends Cat { }
    static sealed class Vehicle permits Vehicle.Car, Vehicle.Bike {
        static final class Car extends Vehicle { }
        static final class Bike extends Vehicle { }
    }

    static int eval(Expr e) {
        if (e instanceof Num) return ((Num) e).v();
        if (e instanceof Add) return eval(((Add) e).l()) + eval(((Add) e).r());
        return -eval(((Neg) e).e);
    }

    public static void main(String[] args) {
        System.out.println(eval(new Add(new Num(1), new Neg(new Num(3)))));
        System.out.println(Expr.class.isSealed() + " " + Expr.class.getPermittedSubclasses().length + " " + Animal.class.getPermittedSubclasses().length + " " + Cat.class.isSealed());
        System.out.println(new Lion() instanceof Animal);
    }
}
