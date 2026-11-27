public abstract class Shape {
    protected String name;
    static int created;
    Shape(String name) {
        this.name = name;
        created++;
    }
    abstract double area();
    public String describe() {
        return name + " with area " + area();
    }
}
