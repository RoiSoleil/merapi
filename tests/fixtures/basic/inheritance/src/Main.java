class Animal {
    protected String name;
    static int count;
    Animal(String name) { this.name = name; count++; }
    String sound() { return "..."; }
    String speak() { return name + " says " + sound(); }
    public String toString() { return "Animal(" + name + ")"; }
}

class Dog extends Animal {
    Dog(String name) { super(name); }
    String sound() { return "woof"; }
    String fetch() { return name + " fetches"; }
}

class Puppy extends Dog {
    Puppy() { super("puppy"); }
    String sound() { return "yip (" + super.sound() + ")"; }
    String speak() { return "little " + super.speak(); }
}

public class Main {
    public static void main(String[] args) {
        Animal[] zoo = {new Animal("cat"), new Dog("rex"), new Puppy()};
        for (Animal a : zoo) {
            System.out.println(a.speak());
            if (a instanceof Dog) {
                Dog d = (Dog) a;
                System.out.println(d.fetch());
            }
        }
        System.out.println(Animal.count + " " + Dog.count);
        System.out.println(zoo[2]);
        Object o = zoo[1];
        System.out.println(o.toString().length());
        System.out.println(zoo[0].getClass() == zoo[1].getClass());
        System.out.println(zoo[1].name);
    }
}
