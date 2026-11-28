interface Shape {
    double PI_ISH = 3.0;

    double area();

    default String describe() {
        return name() + " with area " + area();
    }

    default String name() {
        return "shape";
    }

    static Shape unit() {
        return new Square(1);
    }
}

interface Named {
    default String name() {
        return "named";
    }
}

abstract class Base implements Shape {
    protected final int size;

    protected Base(int size) {
        this.size = size;
    }

    public abstract double area();

    protected Object self() {
        return this;
    }

    @Override
    public String toString() {
        return getClass().getName() + "(" + size + ")";
    }
}

class Square extends Base implements Named, Shape {
    Square(int size) {
        super(size);
    }

    @Override
    public double area() {
        return size * size;
    }

    @Override
    public String name() {
        return Named.super.name() + "/" + Shape.super.name();
    }

    @Override
    protected Square self() {
        return this;
    }

    int sizeViaThis() {
        return Square.this.size + Circle.this.size;
    }

    static String bad() {
        return Named.super.name();
    }

    String bad2() {
        return Point.super.toString() + Base.super.toString();
    }
}

class Circle extends Base {
    Circle(int r) {
        super(r);
    }

    public double area() {
        return PI_ISH * size * size;
    }

    @Override
    public String describe() {
        return "circle: " + super.describe();
    }
}

final class Point {
    private final int x;
    private final int y;

    Point() {
        this(0, 0);
    }

    Point(int x, int y) {
        this.x = x;
        this.y = y;
    }

    static int count;

    static {
        count = 0;
    }

    int sum() {
        return x + y;
    }
}

public class Main {
    public static void main(String[] args) {
        Shape[] shapes = {new Square(2), new Circle(1), Shape.unit()};
        for (Shape s : shapes) {
            System.out.println(s.describe());
        }
        Square sq = new Square(3);
        System.out.println(sq.self().sizeViaThis() + " " + sq.name());
        System.out.println(new Point(2, 3).sum() + new Point().sum() + Point.count);
        System.out.println(Shape.PI_ISH + " " + sq);
        Object o = sq;
        System.out.println(o instanceof Named);
    }
}
