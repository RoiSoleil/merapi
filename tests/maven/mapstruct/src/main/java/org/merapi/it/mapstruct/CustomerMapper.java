package org.merapi.it.mapstruct;

import java.util.List;
import org.mapstruct.Mapper;
import org.mapstruct.Mapping;
import org.mapstruct.factory.Mappers;
import org.merapi.it.core.Customer;

@Mapper
public interface CustomerMapper {
    CustomerMapper INSTANCE = Mappers.getMapper(CustomerMapper.class);

    @Mapping(target = "fullName", source = "name")
    @Mapping(target = "tier", expression = "java(customer.tier().name())")
    CustomerDto toDto(Customer customer);

    List<CustomerDto> toDtos(List<Customer> customers);
}
