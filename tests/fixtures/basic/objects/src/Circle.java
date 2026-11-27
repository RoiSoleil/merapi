public class Circle extends Shape {
    private final double r;
    Circle(double r) {
        super("circle");
        this.r = r;
    }
    double area() { return 3 * r * r; }
}
