@interface BadOverload {
    int value(String... x);
    String value();
}

@BadOverload("x")
class OverVar {}

@BadOverload(1)
class OverWrongValue {}
