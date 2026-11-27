public class Rect extends Shape {
    double w = 1, h = 1;
    Rect() {
        this(2, 3);
    }
    Rect(double w, double h) {
        super("rect");
        this.w = w;
        this.h = h;
    }
    double area() { return w * h; }
    @Override
    public String describe() {
        return "[" + super.describe() + "]";
    }
}
