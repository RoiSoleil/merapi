package app;

interface Source {
    Object next();

    Number count(int n) throws Exception;
}

class Animal {
    Animal self() {
        return this;
    }

    Object describe() {
        return "animal";
    }

    public String kind() {
        return "animal";
    }
}

class Dog extends Animal {
    @Override
    Dog self() {
        return this;
    }

    @Override
    public String describe() {
        return "dog";
    }
}

class Puppy extends Dog {
    @Override
    public String kind() {
        return "puppy";
    }
}

class Named {
    public String next() {
        return "named-next";
    }

    public Integer count(int n) {
        return n * 2;
    }
}

class Inherits extends Named implements Source {
}

class Direct implements Source {
    public String next() {
        return "direct";
    }

    public Long count(int n) {
        return (long) n;
    }
}

public class Main extends Helper {
    public static void main(String[] args) throws Exception {
        Animal a = new Dog();
        System.out.println(a.self().getClass().getName() + " " + a.describe());
        Animal p = new Puppy();
        System.out.println(p.self().getClass().getName() + " " + p.describe() + " " + p.kind());
        Source s = new Inherits();
        System.out.println(s.next() + " " + s.count(21));
        Source d = new Direct();
        System.out.println(d.next() + " " + d.count(5));
        Main m = new Main();
        System.out.println(m.help() + " " + m.shared());
    }
}
