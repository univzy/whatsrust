// Copyright (c) 2025 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use whatsrust_engine::{Jid, NodeBuilder, wacore_binary::NodeRef};

use super::{child, iq, text};
use crate::Client;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderDetails {
    pub id: String,
    /// Creation time in Unix seconds.
    pub created_at: i64,
    pub catalog_id: String,
    pub price: OrderPrice,
    pub products: Vec<OrderProduct>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct OrderPrice {
    pub subtotal: i64,
    pub total: i64,
    pub currency: String,
    pub price_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrderProduct {
    pub id: String,
    pub image_id: String,
    pub image_url: String,
    pub price: i64,
    pub currency: String,
    pub name: String,
    pub quantity: i64,
    pub variant_info: VariantInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VariantInfo {
    pub properties: String,
}

impl Client {
    /// Fetches an order identified by the ID and token from an order message.
    pub async fn get_order_details(&self, order_id: &str, token: &str) -> Result<OrderDetails> {
        ensure!(
            !order_id.is_empty() && !token.is_empty(),
            "order ID and token are required"
        );
        let order = NodeBuilder::new("order")
            .attr("op", "get")
            .attr("id", order_id)
            .children([
                NodeBuilder::new("image_dimensions")
                    .children([
                        NodeBuilder::new("width").bytes(b"100").build(),
                        NodeBuilder::new("height").bytes(b"100").build(),
                    ])
                    .build(),
                NodeBuilder::new("token").bytes(token.as_bytes()).build(),
            ])
            .build();
        let request = iq("fb:thrift_iq", "get", Some(Jid::pn("")), order).attr("smax_id", "5");
        let response = self.send_iq_node(request.build(), None).await?;
        parse_order(child(response.get(), "order")?)
    }
}

fn amount(node: &NodeRef<'_>, tag: &str) -> Result<i64> {
    let value = text(node, tag);
    if value.is_empty() {
        return Ok(0);
    }
    value
        .parse()
        .with_context(|| format!("invalid order {tag}"))
}

fn parse_price(node: &NodeRef<'_>) -> Result<OrderPrice> {
    Ok(OrderPrice {
        subtotal: amount(node, "subtotal")?,
        total: amount(node, "total")?,
        currency: text(node, "currency"),
        price_status: text(node, "price_status"),
    })
}

fn parse_product(node: &NodeRef<'_>) -> Result<OrderProduct> {
    let image = node.get_optional_child("image");
    let variant = node.get_optional_child("variant_info");
    Ok(OrderProduct {
        id: text(node, "id"),
        image_id: image.map_or_else(String::new, |image| text(image, "id")),
        image_url: image.map_or_else(String::new, |image| text(image, "url")),
        price: amount(node, "price")?,
        currency: text(node, "currency"),
        name: text(node, "name"),
        quantity: amount(node, "quantity")?,
        variant_info: VariantInfo {
            properties: variant.map_or_else(String::new, |variant| text(variant, "properties")),
        },
    })
}

fn parse_order(node: &NodeRef<'_>) -> Result<OrderDetails> {
    let mut attrs = node.attrs();
    Ok(OrderDetails {
        id: attrs.required_string("id")?.into_owned(),
        created_at: attrs
            .required_string("creation_ts")?
            .parse()
            .context("invalid order creation timestamp")?,
        catalog_id: node
            .get_optional_child("catalog")
            .map_or_else(String::new, |catalog| text(catalog, "id")),
        price: node
            .get_optional_child("price")
            .map(parse_price)
            .transpose()?
            .unwrap_or_default(),
        products: node
            .get_children_by_tag("product")
            .map(parse_product)
            .collect::<Result<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_order_prices_without_floating_point() {
        let order = NodeBuilder::new("order")
            .attr("id", "order-1")
            .attr("creation_ts", "123")
            .children([
                NodeBuilder::new("price")
                    .children([
                        NodeBuilder::new("total").bytes(b"20075").build(),
                        NodeBuilder::new("currency").bytes(b"IDR").build(),
                    ])
                    .build(),
                NodeBuilder::new("product")
                    .children([
                        NodeBuilder::new("id").bytes(b"product").build(),
                        NodeBuilder::new("quantity").bytes(b"2").build(),
                    ])
                    .build(),
            ])
            .build();
        let order = parse_order(&order.as_node_ref()).unwrap();
        assert_eq!(order.created_at, 123);
        assert_eq!(order.price.total, 20075);
        assert_eq!(order.price.currency, "IDR");
        assert_eq!(order.products[0].quantity, 2);
    }
}
